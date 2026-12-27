//! # netdecimal-core
//!
//! The arithmetic of the .NET `System.Decimal`, in safe Rust, without any Python dependency.
//!
//! ```
//! use netdecimal_core::{Decimal, MidpointRounding};
//!
//! let a: Decimal = "1.50".parse()?;
//! let b = Decimal::from(2);
//! assert_eq!(a.try_mul(&b)?.to_string(), "3.00");                     // the scale of the operands is kept
//! assert_eq!(Decimal::from(1).try_div(&Decimal::from(3))?.to_string(), "0.3333333333333333333333333333");
//! assert_eq!("2.5".parse::<Decimal>()?.round(0, MidpointRounding::ToEven).to_string(), "2");
//! assert!(Decimal::MAX.try_add(&Decimal::from(1)).is_err());          // 96-bit range: overflow is an error
//! # Ok::<(), netdecimal_core::Error>(())
//! ```
//!
//! ## Representation
//!
//! A value is a sign, a 96-bit unsigned magnitude `m` (so `m < 2^96`) and a scale `s` between 0 and 28: the value is
//! `(-1)^neg * m / 10^s`. The scale is kept (`1.50` stays `1.50`), as in .NET.
//!
//! ## How an operation works
//!
//! Every operation first computes the exact result, then *fits* it to the representation:
//!
//! 1. the scale is capped at 28;
//! 2. if the magnitude then needs more than 96 bits, the scale is lowered one digit at a time until it fits;
//! 3. a result that has to lose digits is rounded **half to even** (a pending remainder breaks a tie upward);
//! 4. if nothing fits at scale 0, the operation fails with [`Error::Overflow`].
//!
//! Most operations stay in `u128` arithmetic; operands that do not fit use `num-bigint` (the *slow path*). Both paths give the
//! same result (checked by the property tests and by the `fuzz_fit` differential fuzz target).
//!
//! ## Division
//!
//! The quotient is computed to at least 30 fractional digits, fitted, and its trailing zeros are removed down to the *preferred
//! scale* (`max(scale_a - scale_b, 0)` when the quotient is exact, 0 otherwise), as .NET does.
//!
//! ## Safety and threads
//!
//! The crate forbids `unsafe` code, has no global mutable state, no lock and no atomic: every function is pure over `Copy` values and
//! an immutable table. A data race or a deadlock cannot occur; `Decimal` is `Send + Sync` (asserted in `tests/threads.rs`).
//!
//! ## Known differences from .NET
//!
//! The scale .NET gives to a zero result (`0` or `0.0`) depends on internal details that are not reproduced; the value is the same.
//! The remainder of extreme operands is inexact in .NET and exact here. See the package README for the measured agreement.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

// The examples of the README are compiled and run by `cargo test`, so they cannot go stale.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;

mod format;
#[cfg(feature = "json")]
pub mod json;
mod number;
mod traits;
mod u256;
use num_bigint::BigUint;
use num_integer::Integer;
use num_traits::{ToPrimitive, Zero};
pub use number::{NumberFormat, NumberStyles, CULTURES};
use u256::U256;

// Exclusive upper bound of the magnitude: `2^96` (the largest magnitude is `2^96 - 1 = 79228162514264337593543950335`).
const LIM: u128 = 1u128 << 96;
const fn p10_table() -> [u128; 39] {
    let mut a = [1u128; 39];
    let mut i = 1;
    while i < 39 {
        a[i] = a[i - 1] * 10;
        i += 1;
    }
    a
}
// Powers of ten from `10^0` to `10^38` (the largest that fits in a `u128`).
static P10: [u128; 39] = p10_table();

/// A .NET `System.Decimal`: a sign, a 96-bit magnitude and a scale from 0 to 28. The value is `(-1)^neg * m / 10^s`.
///
/// The scale is part of the value: `1.5` and `1.50` are *equal as numbers* ([`Decimal::compare`]) but *different as
/// values* (`==` and `Hash` compare sign, magnitude and scale, and [`Display`](std::fmt::Display) prints the scale). For
/// that reason `Decimal` implements `Eq` and `Hash` but not `Ord`.
///
/// The fields are private: every `Decimal` upholds `m < 2^96`, `s <= 28` and "zero is never negative", whatever the
/// caller does. Build one with [`FromStr`](std::str::FromStr), [`Decimal::from_parts`], [`From`] an integer, or the
/// arithmetic methods.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Decimal {
    neg: bool,
    m: u128,
    s: u32,
}
/// Why an operation failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Error {
    /// The result does not fit in 96 bits, even at scale 0 (.NET `OverflowException`).
    Overflow,
    /// Division or remainder by zero (.NET `DivideByZeroException`).
    DivideByZero,
    /// `clamp` was given a lower bound above the upper bound, or `NumberStyles` that a decimal cannot use (.NET `ArgumentException`).
    Range,
    /// The text is not a decimal number (.NET `FormatException`).
    Format,
    /// Four integers that are not the bits of a decimal (.NET `ArgumentException`: "Value was invalid.").
    Bits,
}
/// Result of an operation: a value, or the reason it failed.
pub type Result<T = Decimal, E = Error> = std::result::Result<T, E>;

fn big_p10(k: u32) -> BigUint {
    BigUint::from(10u32).pow(k)
}

#[inline]
fn round_div(u: u128, p: u128, sticky: bool) -> u128 {
    let (q, r) = divrem_u128(u, p);
    let twice = r * 2;
    if twice > p || (twice == p && (sticky || q & 1 == 1)) {
        q + 1
    } else {
        q
    }
}

/// Fit an exact value `u * 10^-s` (plus a tiny positive remainder when `sticky`) to the representation.
/// Fits the exact value `u * 10^-s` to the representation, in `u128` arithmetic.
///
/// `sticky` says that the true value is slightly larger than `u * 10^-s` (a non-zero remainder was dropped earlier), which
/// decides ties when rounding half to even.
///
/// # Errors
///
/// [`Error::Overflow`] when the value does not fit in 96 bits at scale 0.
pub fn fit_u128(neg: bool, u: u128, s: u32, sticky: bool) -> Result {
    let mut target = s.min(28);
    // Skip the targets that cannot work: the scaled value must be below 2^96, which is a cheap comparison,
    // so that the (slow) rounding division runs once instead of once per candidate scale.
    while target > 0 && target <= s {
        let k = s - target;
        let too_big = match P10.get(k as usize).and_then(|p| LIM.checked_mul(*p)) {
            Some(limit) => u >= limit,
            None => false,
        };
        if !too_big || k > 38 {
            break;
        }
        target -= 1;
    }
    loop {
        let m = if target < s {
            let k = s - target;
            if k > 38 {
                0
            } else {
                round_div(u, P10[k as usize], sticky)
            }
        } else {
            u
        };
        if m < LIM {
            return Ok(Decimal {
                neg: neg && m != 0,
                m,
                s: target,
            });
        }
        if target == 0 {
            return Err(Error::Overflow);
        }
        target -= 1;
    }
}

/// Same as [`fit_u128`] for a magnitude of any size (the slow path).
///
/// # Errors
///
/// [`Error::Overflow`] when the value does not fit in 96 bits at scale 0.
#[doc(hidden)]
pub fn fit_big(neg: bool, u: &BigUint, s: u32, sticky: bool) -> Result {
    if let Some(v) = u.to_u128() {
        return fit_u128(neg, v, s, sticky);
    }
    let mut target = s.min(28);
    // Dropping more digits than `u` has bits (so more than it has digits) leaves zero. Deciding that here keeps the power of ten
    // no longer than `u` itself: without it a huge `s` would allocate gigabytes.
    if u64::from(s - target) > u.bits() {
        return Ok(Decimal {
            neg: false,
            m: 0,
            s: target,
        });
    }
    loop {
        let m = if target < s {
            let p = big_p10(s - target);
            let (q, r) = u.div_rem(&p);
            let twice: BigUint = &r << 1;
            if twice > p || (twice == p && (sticky || q.is_odd_big())) {
                q + 1u32
            } else {
                q
            }
        } else {
            u.clone()
        };
        if let Some(v) = m.to_u128() {
            if v < LIM {
                return Ok(Decimal {
                    neg: neg && v != 0,
                    m: v,
                    s: target,
                });
            }
        }
        if target == 0 {
            return Err(Error::Overflow);
        }
        target -= 1;
    }
}
/// Same as [`fit_u128`] for a magnitude of up to 256 bits, without allocation (safe fixed-size arithmetic).
///
/// # Errors
///
/// [`Error::Overflow`] when the value does not fit in 96 bits at scale 0.
fn fit_u256(neg: bool, u: U256, s: u32, sticky: bool) -> Result {
    if let Some(v) = u.to_u128() {
        return fit_u128(neg, v, s, sticky);
    }
    let mut target = s.min(28);
    // Skip the scales that cannot work (value must stay below 2^96): one comparison each instead of a full division.
    while target > 0 && s - target <= 38 && u >= U256::mul(LIM, P10[(s - target) as usize]) {
        target -= 1;
    }
    loop {
        let k = s - target;
        let m = if k == 0 {
            Some(u)
        } else if k > 57 {
            Some(U256::ZERO) // below 10^-1: a value under 2^190 is far below half of 10^58
        } else {
            // divide by 10^k in chunks of at most 10^19, keeping the full remainder
            let (mut q, mut r_full, mut mult, mut left) = (u, U256::ZERO, 1u128, k);
            while left > 0 {
                let c = left.min(19);
                let d = P10[c as usize] as u64;
                let (q2, r) = q.divrem_u64(d);
                r_full = r_full
                    .checked_add(U256::mul(u128::from(r), mult))
                    .unwrap_or(r_full);
                mult = mult.wrapping_mul(u128::from(d));
                q = q2;
                left -= c;
            }
            let p = if k <= 38 {
                U256::from_u128(P10[k as usize])
            } else {
                U256::mul(P10[38], P10[(k - 38) as usize])
            };
            let twice = r_full.checked_shl1().unwrap_or(U256 {
                hi: u128::MAX,
                lo: u128::MAX,
            });
            if twice > p || (twice == p && (sticky || q.is_odd())) {
                q.checked_add(U256::from_u128(1))
            } else {
                Some(q)
            }
        };
        if let Some(v) = m.and_then(U256::to_u128) {
            if v < LIM {
                return Ok(Decimal {
                    neg: neg && v != 0,
                    m: v,
                    s: target,
                });
            }
        }
        if target == 0 {
            return Err(Error::Overflow);
        }
        target -= 1;
    }
}

trait OddBig {
    fn is_odd_big(&self) -> bool;
}
impl OddBig for BigUint {
    fn is_odd_big(&self) -> bool {
        self.bit(0)
    }
}

/// Parses decimal text: optional sign, digits with an optional point, optional exponent (`1.5e3`); surrounding spaces are ignored.
///
/// A value with more than 28 decimals is rounded half to even to the 28-digit scale, as `decimal.Parse` does.
///
/// # Errors
///
/// [`Error::Format`] for anything that is not a number, [`Error::Overflow`] for a value larger than the 96-bit range.
fn parse(text: &str) -> Result {
    let t = text.trim().as_bytes();
    if t.is_empty() {
        return Err(Error::Format);
    }
    let mut i = 0;
    let mut neg = false;
    if t[0] == b'+' || t[0] == b'-' {
        neg = t[0] == b'-';
        i = 1;
    }
    let mut digits: Vec<u8> = Vec::with_capacity(t.len());
    let mut frac: i64 = 0;
    let mut dot = false;
    while i < t.len() {
        let c = t[i];
        if c.is_ascii_digit() {
            digits.push(c - b'0');
            if dot {
                frac += 1;
            }
        } else if c == b'.' && !dot {
            dot = true;
        } else {
            break;
        }
        i += 1;
    }
    if digits.is_empty() {
        return Err(Error::Format);
    }
    let mut exp: i64 = 0;
    if i < t.len() {
        if t[i] != b'e' && t[i] != b'E' {
            return Err(Error::Format);
        }
        i += 1;
        let mut eneg = false;
        if i < t.len() && (t[i] == b'+' || t[i] == b'-') {
            eneg = t[i] == b'-';
            i += 1;
        }
        if i >= t.len() {
            return Err(Error::Format);
        }
        while i < t.len() {
            if !t[i].is_ascii_digit() {
                return Err(Error::Format);
            }
            exp = exp.saturating_mul(10).saturating_add((t[i] - b'0') as i64);
            if exp > 100_000 {
                exp = 100_000;
            }
            i += 1;
        }
        if eneg {
            exp = -exp;
        }
    }
    // strip leading zeros of the digit string
    let lead = digits.iter().take_while(|&&d| d == 0).count();
    let sig = &digits[lead..];
    let scale: i64 = frac - exp;
    if sig.is_empty() {
        return Ok(Decimal {
            neg: false,
            m: 0,
            s: scale.clamp(0, 28) as u32,
        });
    }
    // digits before the decimal point after scaling: len - scale
    let magnitude_digits = sig.len() as i64 - scale; // value ~ 10^magnitude_digits
    if magnitude_digits > 40 {
        return Err(Error::Overflow);
    }
    if magnitude_digits < -40 {
        return Ok(Decimal {
            neg: false,
            m: 0,
            s: scale.clamp(0, 28) as u32,
        });
    }
    let (value, s): (BigUint, u32) = if sig.len() <= 38 {
        let mut v: u128 = 0;
        for &d in sig {
            v = v * 10 + d as u128;
        }
        if scale < 0 {
            let k = (-scale) as u32;
            if k <= 38 {
                match v.checked_mul(P10[k as usize]) {
                    Some(x) => return fit_u128(neg, x, 0, false),
                    None => (BigUint::from(v) * big_p10(k), 0),
                }
            } else {
                (BigUint::from(v) * big_p10(k), 0)
            }
        } else {
            return fit_u128(neg, v, scale as u32, false);
        }
    } else {
        let s: String = sig.iter().map(|d| (b'0' + d) as char).collect();
        let v = BigUint::parse_bytes(s.as_bytes(), 10).ok_or(Error::Format)?;
        if scale < 0 {
            (v * big_p10((-scale) as u32), 0)
        } else {
            (v, scale as u32)
        }
    };
    fit_big(neg, &value, s, false)
}

/// Reads the text as `decimal.TryParse(text, NumberStyles.Number, CultureInfo.InvariantCulture)` does and returns it as plain `[-]digits[.digits]`,
/// or `None` when .NET would refuse it.
///
/// `NumberStyles.Number` allows white space (space and U+0009 to U+000D) around the number, one sign before or after it (not both, and no
/// space between a leading sign and the digits), a point, and commas between the digits before the point (`1,000.5`, and `1,,0` too).
/// No exponent, no currency, no parentheses, and only ASCII digits. Trailing U+0000 characters are ignored, as in .NET.
fn dotnet_number(text: &str) -> Option<String> {
    let t = text.as_bytes();
    let white = |c: u8| c == b' ' || (b'\t'..=b'\r').contains(&c);
    let mut i = 0;
    while i < t.len() && white(t[i]) {
        i += 1;
    }
    let mut neg = false;
    let mut signed = false;
    if i < t.len() && (t[i] == b'+' || t[i] == b'-') {
        neg = t[i] == b'-';
        signed = true;
        i += 1;
    }
    let (mut whole, mut frac) = (String::new(), String::new());
    let (mut dot, mut any) = (false, false);
    while i < t.len() {
        let c = t[i];
        if c.is_ascii_digit() {
            any = true;
            if dot { &mut frac } else { &mut whole }.push(c as char);
        } else if c == b'.' && !dot {
            dot = true;
        } else if c == b',' && any && !dot {
            // a group separator between digits is dropped
        } else {
            break;
        }
        i += 1;
    }
    if !any {
        return None;
    }
    while i < t.len() {
        if white(t[i]) {
            i += 1;
        } else if !signed && (t[i] == b'+' || t[i] == b'-') {
            neg = t[i] == b'-';
            signed = true;
            i += 1;
        } else {
            break;
        }
    }
    if t[i..].iter().any(|&c| c != 0) {
        return None;
    }
    let mut out = String::with_capacity(whole.len() + frac.len() + 3);
    if neg {
        out.push('-');
    }
    out.push_str(if whole.is_empty() { "0" } else { &whole });
    if !frac.is_empty() {
        out.push('.');
        out.push_str(&frac);
    }
    Some(out)
}

/// Formats a value in invariant culture with all its decimals (`1.50` stays `1.50`; a zero is printed without a sign).
fn to_string(d: &Decimal) -> String {
    let digits = d.m.to_string();
    let s = d.s as usize;
    let mut out = String::with_capacity(digits.len() + 3);
    if d.neg && d.m != 0 {
        out.push('-');
    }
    if s == 0 {
        out.push_str(&digits);
    } else if digits.len() <= s {
        out.push_str("0.");
        for _ in 0..(s - digits.len()) {
            out.push('0');
        }
        out.push_str(&digits);
    } else {
        out.push_str(&digits[..digits.len() - s]);
        out.push('.');
        out.push_str(&digits[digits.len() - s..]);
    }
    out
}

fn align(a: &Decimal, b: &Decimal) -> Option<(u128, u128, u32)> {
    let s = a.s.max(b.s);
    let ua = a.m.checked_mul(P10[(s - a.s) as usize])?;
    let ub = b.m.checked_mul(P10[(s - b.s) as usize])?;
    Some((ua, ub, s))
}
fn align_big(a: &Decimal, b: &Decimal) -> (BigUint, BigUint, u32) {
    let s = a.s.max(b.s);
    (
        BigUint::from(a.m) * big_p10(s - a.s),
        BigUint::from(b.m) * big_p10(s - b.s),
        s,
    )
}

/// `a + b`, or `a - b` when `sub` is true. The result scale is the larger of the two scales (before fitting).
///
/// # Errors
///
/// [`Error::Overflow`] when the result does not fit.
fn add_sub(a: &Decimal, b: &Decimal, sub: bool) -> Result {
    let bsign = if b.m == 0 { false } else { b.neg != sub };
    if let Some((ua, ub, s)) = align(a, b) {
        if a.neg == bsign || a.m == 0 || b.m == 0 {
            // same signs (or a zero operand): add magnitudes with the sign of the non-zero one
            let neg = if a.m != 0 { a.neg } else { bsign };
            if let Some(sum) = ua.checked_add(ub) {
                return fit_u128(neg, sum, s, false);
            }
        } else {
            let (neg, diff) = if ua >= ub {
                (a.neg, ua - ub)
            } else {
                (bsign, ub - ua)
            };
            return fit_u128(neg && diff != 0, diff, s, false);
        }
    }
    let s = a.s.max(b.s);
    let ua = U256::mul(a.m, P10[(s - a.s) as usize]);
    let ub = U256::mul(b.m, P10[(s - b.s) as usize]);
    if a.neg == bsign || a.m == 0 || b.m == 0 {
        let neg = if a.m != 0 { a.neg } else { bsign };
        let sum = ua.checked_add(ub).unwrap_or(U256 {
            hi: u128::MAX,
            lo: u128::MAX,
        });
        fit_u256(neg, sum, s, false)
    } else if ua >= ub {
        let d = ua.sub(ub);
        fit_u256(a.neg && !d.is_zero(), d, s, false)
    } else {
        fit_u256(bsign, ub.sub(ua), s, false)
    }
}

/// `a * b`. The exact result has scale `a.s + b.s`, which is then fitted (so it may lose digits above scale 28).
///
/// # Errors
///
/// [`Error::Overflow`] when the result does not fit.
fn mul(a: &Decimal, b: &Decimal) -> Result {
    let neg = a.neg != b.neg;
    let s = a.s + b.s;
    let mut r = match a.m.checked_mul(b.m) {
        // Common case: the product already fits and needs no rescaling.
        Some(p) if p < LIM && p != 0 && s <= 28 => {
            return Ok(Decimal { neg, m: p, s });
        }
        Some(p) => fit_u128(neg, p, s, false)?,
        None => fit_u256(neg, U256::mul(a.m, b.m), s, false)?,
    };
    if r.m == 0 {
        r.s = mul_zero_scale(a, b);
        r.neg = false;
    }
    Ok(r)
}

/// Scale .NET gives a zero product, which depends on which of its two internal
/// multiplication paths ran (observed by differential testing against .NET).
///
/// * Both mantissas below 2^32 (fast path): the natural scale `sa + sb`,
///   capped at 28, and 0 once the excess over 28 reaches 20 digits.
/// * Otherwise a zero operand gives scale 0, and an underflowing product gives 28.
fn mul_zero_scale(a: &Decimal, b: &Decimal) -> u32 {
    let small = |m: u128| m < (1u128 << 32);
    let sum = a.s + b.s;
    if small(a.m) && small(b.m) {
        match sum {
            0..=28 => sum,
            29..=47 => 28,
            _ => 0,
        }
    } else if a.m == 0 || b.m == 0 {
        0
    } else {
        28
    }
}

/// Whether `m` is a multiple of 10 (even, and a multiple of 5 since 2^64 = 1 mod 5).
#[inline]
fn ends_in_zero(m: u128) -> bool {
    m & 1 == 0 && ((m >> 64) as u64 % 5 + m as u64 % 5).is_multiple_of(5)
}

/// `(n / d, n % d)` on `u128`. A divisor below 2^32 (the usual business case) is handled with four
/// hardware 64-bit divisions instead of the much slower software 128-bit one.
#[inline]
fn divrem_u128(n: u128, d: u128) -> (u128, u128) {
    if let (Ok(n64), Ok(d64)) = (u64::try_from(n), u64::try_from(d)) {
        return (u128::from(n64 / d64), u128::from(n64 % d64));
    }
    if d <= u128::from(u32::MAX) {
        let d = d as u64;
        let mut rem = 0u64;
        let mut q = 0u128;
        for shift in [96u32, 64, 32, 0] {
            let cur = (rem << 32) | ((n >> shift) as u64 & 0xFFFF_FFFF);
            q = (q << 32) | u128::from(cur / d);
            rem = cur % d;
        }
        (q, u128::from(rem))
    } else {
        let q = n / d;
        (q, n - q * d)
    }
}

/// `a / b`, with the quotient rules described in the crate documentation.
///
/// # Errors
///
/// [`Error::DivideByZero`] when `b` is zero, [`Error::Overflow`] when the quotient does not fit.
fn div(a: &Decimal, b: &Decimal) -> Result {
    if b.m == 0 {
        return Err(Error::DivideByZero);
    }
    let pref_exact = a.s.saturating_sub(b.s);
    if a.m == 0 {
        return Ok(Decimal {
            neg: false,
            m: 0,
            s: pref_exact,
        });
    }
    let neg = a.neg != b.neg;
    let e = (30 + b.s).saturating_sub(a.s); // quotient scale a.s - b.s + e >= 30
    let sq = a.s + e - b.s;
    let (mut d, exact) = match (e <= 38)
        .then(|| a.m.checked_mul(P10[e as usize]))
        .flatten()
    {
        Some(n) => {
            let (q, r) = divrem_u128(n, b.m);
            let d = fit_u128(neg, q, sq, r != 0)?;
            let lossless = r == 0 && (sq - d.s >= 39 || q.is_multiple_of(P10[(sq - d.s) as usize]));
            (d, lossless)
        }
        None if e <= 38 => {
            let (q, r) = U256::mul(a.m, P10[e as usize]).divrem_u128(b.m);
            let d = fit_u256(neg, q, sq, r != 0)?;
            let lossless = r == 0
                && (0..sq - d.s)
                    .try_fold(q, |x, _| {
                        let (y, rr) = x.divrem_u64(10);
                        (rr == 0).then_some(y)
                    })
                    .is_some();
            (d, lossless)
        }
        None => {
            let n = BigUint::from(a.m) * big_p10(e);
            let (q, r) = n.div_rem(&BigUint::from(b.m));
            let d = fit_big(neg, &q, sq, !r.is_zero())?;
            let lossless = r.is_zero() && (&q % big_p10(sq - d.s)).is_zero();
            (d, lossless)
        }
    };
    // Exact only if nothing was dropped while fitting the quotient into 96 bits.
    let pref = if exact { pref_exact } else { 0 };
    // Most quotients end in a non-zero digit: one cheap test avoids all the divisions.
    let strip = d.s > pref && ends_in_zero(d.m);
    // Strip trailing zeros in chunks of 10^16, 10^8, ... 10 (binary-search like), each tried while it still applies.
    for (k, p) in [
        (16u32, 10_000_000_000_000_000u128),
        (8, 100_000_000),
        (4, 10_000),
        (2, 100),
        (1, 10),
    ] {
        while strip && d.s >= pref + k {
            let (q, r) = divrem_u128(d.m, p);
            if r != 0 {
                break;
            }
            d.m = q;
            d.s -= k;
        }
    }
    d.neg = d.neg && d.m != 0;
    Ok(d)
}

/// Compares the absolute values of `a` and `b`, whatever their scales.
fn cmp_mag(a: &Decimal, b: &Decimal) -> std::cmp::Ordering {
    match align(a, b) {
        Some((x, y, _)) => x.cmp(&y),
        None => {
            let s = a.s.max(b.s);
            U256::mul(a.m, P10[(s - a.s) as usize]).cmp(&U256::mul(b.m, P10[(s - b.s) as usize]))
        }
    }
}

/// Compares two values by value (scales and the sign of zero are ignored).
fn cmp(a: &Decimal, b: &Decimal) -> std::cmp::Ordering {
    use std::cmp::Ordering::*;
    let (an, bn) = (a.neg && a.m != 0, b.neg && b.m != 0);
    match (an, bn) {
        (false, true) => Greater,
        (true, false) => Less,
        (false, false) => cmp_mag(a, b),
        (true, true) => cmp_mag(b, a),
    }
}

/// `a % b`: the remainder has the sign of `a`. When `|a| < |b|` the result is `a` unchanged (scale included).
///
/// # Errors
///
/// [`Error::DivideByZero`] when `b` is zero.
fn rem(a: &Decimal, b: &Decimal) -> Result {
    if b.m == 0 {
        return Err(Error::DivideByZero);
    }
    if cmp_mag(a, b) == std::cmp::Ordering::Less {
        return Ok(*a);
    }
    match align(a, b) {
        Some((x, y, s)) => fit_u128(a.neg, x % y, s, false),
        None => {
            let (x, y, s) = align_big(a, b);
            fit_big(a.neg, &(x % y), s, false)
        }
    }
}

/// `Math.Round(a, dp, mode)`: rounds to `dp` decimals by `mode`.
///
/// Nothing is added when `dp >= a.s`. The result scale is `min(dp, a.s)`.
fn round(a: &Decimal, dp: u32, mode: MidpointRounding) -> Decimal {
    if dp >= a.s {
        return *a;
    }
    let p = P10[(a.s - dp) as usize];
    let q = a.m / p;
    let r = a.m % p;
    let twice = r * 2;
    let up = match mode {
        MidpointRounding::ToEven => twice > p || (twice == p && q & 1 == 1),
        MidpointRounding::AwayFromZero => twice >= p,
        MidpointRounding::ToZero => false,
        MidpointRounding::ToNegativeInfinity => a.neg && r != 0,
        MidpointRounding::ToPositiveInfinity => !a.neg && r != 0,
    };
    let q = if up { q + 1 } else { q };
    Decimal {
        neg: a.neg && q != 0,
        m: q,
        s: dp,
    }
}

/// Integral part with scale 0: `mode` 0 is `Math.Truncate`, 1 is `Math.Floor`, 2 is `Math.Ceiling` (any other value truncates).
fn integral(a: &Decimal, mode: u8) -> Decimal {
    if a.s == 0 {
        return *a;
    }
    let p = P10[a.s as usize];
    let q = a.m / p;
    let r = a.m % p;
    let q = match mode {
        1 if a.neg && r != 0 => q + 1,
        2 if !a.neg && r != 0 => q + 1,
        _ => q,
    };
    Decimal {
        neg: a.neg && q != 0,
        m: q,
        s: 0,
    }
}

/// The powers of ten `1e0` to `1e28` as `f64`, written as literals so that each is the double nearest to the power, as in .NET.
const DOUBLE_POWERS_10: [f64; 29] = [
    1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16,
    1e17, 1e18, 1e19, 1e20, 1e21, 1e22, 1e23, 1e24, 1e25, 1e26, 1e27, 1e28,
];

/// `(decimal)double` of .NET up to .NET 10: the value rounded to **15 significant digits** (half to even), then made a decimal.
///
/// This is the algorithm of `DecCalc.VarDecFromR8` of the .NET runtime (MIT licence, see `THIRD_PARTY_NOTICES.txt` of the package),
/// ported step by step, so that the result is the same digit for digit, scale included:
///
/// * `0.1` gives `0.1` (not `0.1000000000000000055511151231`), `1/3.0` gives `0.333333333333333`;
/// * a value of 15 digits or more before the decimal point has zeros after them: `1234567890123456789.0` gives `1234567890123460000`;
/// * a magnitude below about `2^-94` gives zero, `NaN`, infinities and a magnitude of `2^96` or more fail.
///
/// **Not** the conversion of .NET 11 and later, which is exact (`0.1` gives `0.1000000000000000055511151231`).
///
/// # Errors
///
/// [`Error::Overflow`] for `NaN`, an infinity, and a magnitude that does not fit in 96 bits.
fn from_f64(x: f64) -> Result {
    round_float(x, 15)
}

/// `(decimal)float` of .NET up to .NET 10: the value rounded to **7 significant digits** (half to even), then made a decimal.
///
/// `DecCalc.VarDecFromR4` is `VarDecFromR8` with 7 digits instead of 15, working on the float widened to a double.
fn from_f32(x: f32) -> Result {
    round_float(f64::from(x), 7)
}

/// The shared algorithm of `VarDecFromR8` (`digits` is 15) and `VarDecFromR4` (7): `x` rounded to `digits` significant digits.
fn round_float(x: f64, digits: i32) -> Result {
    let bits = x.to_bits();
    // GetExponent: the 11 bits of the biased exponent; DBLBIAS = 1022 in the runtime.
    let exp = ((bits >> 52) & 0x7FF) as i32 - 1022;
    let zero = Decimal {
        neg: false,
        m: 0,
        s: 0,
    };
    if exp < -94 {
        return Ok(zero); // too small to round to a single unit of 10^-28 (this also covers 0, -0 and the subnormals)
    }
    if exp > 96 {
        return Err(Error::Overflow); // NaN and the infinities have exp = 1025
    }
    let neg = x < 0.0;
    let mut dbl = x.abs();
    // Round to a 15-digit integer: log10(2) * 2^16 = 19728.3 (integer multiplication, arithmetic shift, as in the runtime).
    let mut power = (digits - 1) - ((exp * 19728) >> 16); // 15 digits: between -14 and 43
    if power >= 0 {
        power = power.min(28);
        dbl *= DOUBLE_POWERS_10[power as usize];
    } else if power != -1 || dbl >= 10f64.powi(digits) {
        dbl /= DOUBLE_POWERS_10[(-power) as usize];
    } else {
        power = 0; // not scaled
    }
    if dbl < 10f64.powi(digits - 1) && power < 28 {
        dbl *= 10.0;
        power += 1;
    }
    // Round to an integer, half to even (`Math.Round`, or the equivalent manual rounding of the runtime).
    let whole = dbl.floor();
    let frac = dbl - whole;
    let mut mant = whole as u64;
    if frac > 0.5 || (frac == 0.5 && mant & 1 == 1) {
        mant += 1;
    }
    if mant == 0 {
        return Ok(zero);
    }
    if power < 0 {
        // power factors of ten were scaled away: put them back (at most 14, 8 for a float), the scale is 0.
        let m = u128::from(mant) * P10[(-power) as usize];
        return if m < LIM {
            Ok(Decimal { neg, m, s: 0 })
        } else {
            Err(Error::Overflow)
        }; // cannot happen below 2^96; kept as a guard
    }
    // Remove trailing zeros while the scale allows it: at most 14 digits, tried by 8, 4, 2 and 1 as the runtime does.
    let mut power = power as u32;
    let mut lmax = power.min(digits as u32 - 1);
    for (step, den) in [(8u32, 100_000_000u64), (4, 10_000), (2, 100), (1, 10)] {
        if lmax >= step && mant.is_multiple_of(den) {
            mant /= den;
            power -= step;
            lmax -= step;
        }
    }
    Ok(Decimal {
        neg,
        m: u128::from(mant),
        s: power,
    })
}

/// The `(decimal)double` cast of .NET 11 and later: the exact value of the double, rounded half to even to fit.
///
/// The scale is the number of decimals the double really has, capped at 28 and lowered until the value fits in 96 bits
/// (`0.5` gives `0.5`, `0.1` gives `0.1000000000000000055511151231`, `1e22` gives `10000000000000000000000`).
/// A magnitude that rounds to zero gives zero with scale 0.
///
/// # Errors
///
/// [`Error::Overflow`] for `NaN`, an infinity, and a magnitude that does not fit in 96 bits.
fn from_f64_exact(x: f64) -> Result {
    let bits = x.to_bits();
    let biased = ((bits >> 52) & 0x7FF) as i32;
    if biased == 0x7FF {
        return Err(Error::Overflow);
    }
    let frac = bits & ((1u64 << 52) - 1);
    let (mut m, mut e) = if biased == 0 {
        (frac, -1074)
    } else {
        (frac | (1u64 << 52), biased - 1075)
    };
    let neg = bits >> 63 == 1;
    if m == 0 {
        return Ok(Decimal {
            neg: false,
            m: 0,
            s: 0,
        });
    }
    let tz = m.trailing_zeros() as i32;
    m >>= tz;
    e += tz;
    if e >= 0 {
        if (64 - m.leading_zeros() as i32) + e > 96 {
            return Err(Error::Overflow);
        }
        return fit_u128(neg, u128::from(m) << e, 0, false);
    }
    let k = (-e) as u32; // the exact decimal has k decimals: m * 5^k / 10^k
    let r = match 5u128
        .checked_pow(k)
        .and_then(|p| p.checked_mul(u128::from(m)))
    {
        Some(n) => fit_u128(neg, n, k, false),
        None => fit_big(neg, &(BigUint::from(5u32).pow(k) * m), k, false),
    }?;
    Ok(if r.m == 0 {
        Decimal {
            neg: false,
            m: 0,
            s: 0,
        }
    } else {
        r
    })
}

/// Builds a value from an integer (scale 0).
///
/// # Errors
///
/// [`Error::Overflow`] when the integer needs more than 96 bits.
fn from_i128(v: i128) -> Result {
    fit_u128(v < 0, v.unsigned_abs(), 0, false)
}

/// How [`Decimal::round`] rounds (.NET `MidpointRounding`): the two midpoint rules, and the three directed modes that ignore the midpoint.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum MidpointRounding {
    /// Round to the nearest even digit (banker's rounding, the .NET default).
    #[default]
    ToEven,
    /// Round to the nearest value, a value exactly halfway away from zero.
    AwayFromZero,
    /// Round towards zero (the directed mode `MidpointRounding.ToZero`, .NET Core 3.0 and later).
    ToZero,
    /// Round towards negative infinity (`MidpointRounding.ToNegativeInfinity`).
    ToNegativeInfinity,
    /// Round towards positive infinity (`MidpointRounding.ToPositiveInfinity`).
    ToPositiveInfinity,
}

impl Decimal {
    /// The number of digits after the decimal point is at most this.
    pub const MAX_SCALE: u32 = 28;
    /// Zero, with scale 0.
    pub const ZERO: Decimal = Decimal {
        neg: false,
        m: 0,
        s: 0,
    };
    /// One, with scale 0.
    pub const ONE: Decimal = Decimal {
        neg: false,
        m: 1,
        s: 0,
    };
    /// Minus one, with scale 0.
    pub const MINUS_ONE: Decimal = Decimal {
        neg: true,
        m: 1,
        s: 0,
    };
    /// The largest value, `79228162514264337593543950335`.
    pub const MAX: Decimal = Decimal {
        neg: false,
        m: LIM - 1,
        s: 0,
    };
    /// The smallest value, `-79228162514264337593543950335`.
    pub const MIN: Decimal = Decimal {
        neg: true,
        m: LIM - 1,
        s: 0,
    };

    /// Builds the value `(-1)^negative * mantissa / 10^scale`. A zero mantissa is never negative (the sign is dropped).
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] when `mantissa` needs more than 96 bits or `scale` is above 28.
    ///
    /// ```
    /// use netdecimal_core::Decimal;
    /// let d = Decimal::from_parts(true, 150, 2)?;
    /// assert_eq!(d.to_string(), "-1.50");
    /// assert!(Decimal::from_parts(false, 1, 29).is_err());
    /// # Ok::<(), netdecimal_core::Error>(())
    /// ```
    pub fn from_parts(negative: bool, mantissa: u128, scale: u32) -> Result {
        if mantissa >= LIM || scale > Self::MAX_SCALE {
            return Err(Error::Overflow);
        }
        Ok(Decimal {
            neg: negative && mantissa != 0,
            m: mantissa,
            s: scale,
        })
    }

    /// `true` for a value below zero (never `true` for zero, whatever its scale).
    #[must_use]
    pub const fn is_negative(&self) -> bool {
        self.neg
    }

    /// The magnitude: the value without sign and decimal point, below `2^96`.
    #[must_use]
    pub const fn mantissa(&self) -> u128 {
        self.m
    }

    /// The scale: the number of digits after the decimal point, 0 to 28.
    #[must_use]
    pub const fn scale(&self) -> u32 {
        self.s
    }

    /// `decimal.GetBits`: the low, middle and high 32 bits of the magnitude, then the flags (the scale in bits 16 to 23, the sign in bit 31).
    ///
    /// ```
    /// use netdecimal_core::Decimal;
    /// let d: Decimal = "-1.50".parse()?;
    /// assert_eq!(d.to_bits(), [150, 0, 0, i32::MIN | 2 << 16]);
    /// # Ok::<(), netdecimal_core::Error>(())
    /// ```
    #[must_use]
    pub const fn to_bits(&self) -> [i32; 4] {
        let flags = (self.s << 16) | if self.neg { 1 << 31 } else { 0 };
        [
            self.m as u32 as i32,
            (self.m >> 32) as u32 as i32,
            (self.m >> 64) as u32 as i32,
            flags as i32,
        ]
    }

    /// `decimal.TryParse(text, out d)` in the invariant culture, that is `NumberStyles.Number`: white space and one sign around the digits, a
    /// point, commas between the digits, no exponent. `None` where .NET returns `false`: text that is not a number, or a value that does not fit.
    ///
    /// This is not the grammar of [`FromStr`](std::str::FromStr), which also reads an exponent (`"1.5e3"`). More than 28 decimals are rounded half
    /// to even, as `decimal.Parse` does.
    ///
    /// ```
    /// use netdecimal_core::Decimal;
    /// assert_eq!(Decimal::try_parse(" 1,234.50-").unwrap().to_string(), "-1234.50");
    /// assert!(Decimal::try_parse("1e3").is_none());
    /// assert!("1e3".parse::<Decimal>().is_ok());
    /// ```
    #[must_use]
    pub fn try_parse(text: &str) -> Option<Decimal> {
        parse(&dotnet_number(text)?).ok()
    }

    /// `decimal.Parse(text, styles, provider)` for one of the cultures of [`CULTURES`]: the white space, signs, parentheses, currency symbol,
    /// group separators, decimal point and exponent that `styles` allow, with the symbols of `format`. [`NumberStyles::NUMBER`] and
    /// [`NumberFormat::INVARIANT`] are what `decimal.Parse(text)` uses. More than 28 decimals are rounded half to even.
    ///
    /// `dotnet` is the major version of the .NET runtime to imitate: below 11 (use 9) the rules of .NET Core 3.1 to 10; from 11 a space,
    /// U+00A0 and U+202F match each other, in the text and in the separators and symbols of the culture (before, only a space in the
    /// text matched the other two).
    ///
    /// # Errors
    ///
    /// [`Error::Range`] when `styles` has a bit that is not a style or the hexadecimal specifier (.NET throws `ArgumentException`),
    /// [`Error::Format`] when the text is not a number in those styles, [`Error::Overflow`] when it does not fit in 96 bits.
    ///
    /// ```
    /// use netdecimal_core::{Decimal, NumberFormat, NumberStyles};
    /// let fr = NumberFormat::culture("fr-FR").unwrap();
    /// let d = Decimal::parse_styles("1\u{202F}234,50 \u{20AC}", NumberStyles::CURRENCY, fr, 9)?;
    /// assert_eq!(d.to_string(), "1234.50");
    /// assert_eq!(Decimal::parse_styles("(1,5)", NumberStyles::ANY, &NumberFormat::INVARIANT, 9)?.to_string(), "-15");
    /// # Ok::<(), netdecimal_core::Error>(())
    /// ```
    pub fn parse_styles(
        text: &str,
        styles: NumberStyles,
        format: &NumberFormat,
        dotnet: u32,
    ) -> Result {
        if !styles.is_valid() {
            return Err(Error::Range);
        }
        let scanned = number::scan(text, styles, format, dotnet >= 11).ok_or(Error::Format)?;
        if scanned.digits.is_empty() {
            // Zeros keep the scale they were written with (up to 28); a sign is not kept (see `from_parts`).
            return Ok(Decimal {
                neg: false,
                m: 0,
                s: (-i64::from(scanned.scale)).clamp(0, 28) as u32,
            });
        }
        let digits: String = scanned.digits.iter().map(|&d| d as char).collect();
        let exp = i64::from(scanned.scale) - scanned.digits.len() as i64;
        parse(&format!(
            "{}{digits}e{exp}",
            if scanned.neg { "-" } else { "" }
        ))
    }

    /// `decimal.TryParse(text, styles, provider, out d)`: `Ok(None)` where .NET returns `false` (not a number, or it does not fit).
    ///
    /// # Errors
    ///
    /// [`Error::Range`] for `styles` that a decimal cannot use: .NET throws `ArgumentException` there too, it does not return `false`.
    pub fn try_parse_styles(
        text: &str,
        styles: NumberStyles,
        format: &NumberFormat,
        dotnet: u32,
    ) -> Result<Option<Decimal>> {
        match Self::parse_styles(text, styles, format, dotnet) {
            Ok(d) => Ok(Some(d)),
            Err(Error::Range) => Err(Error::Range),
            Err(_) => Ok(None),
        }
    }

    /// `new decimal(int[])`: the inverse of [`Decimal::to_bits`], the scale kept as given. A negative zero loses its sign (see [`Decimal::from_parts`]).
    ///
    /// # Errors
    ///
    /// [`Error::Bits`] when the flags are not valid: a bit set other than the scale (bits 16 to 23) and the sign (bit 31), or a scale above 28.
    ///
    /// ```
    /// use netdecimal_core::Decimal;
    /// let d = Decimal::from_bits([150, 0, 0, i32::MIN | 2 << 16])?;
    /// assert_eq!(d.to_string(), "-1.50");
    /// assert!(Decimal::from_bits([1, 0, 0, 1]).is_err());
    /// # Ok::<(), netdecimal_core::Error>(())
    /// ```
    pub fn from_bits(bits: [i32; 4]) -> Result {
        let flags = bits[3] as u32;
        let scale = (flags >> 16) & 0xFF;
        if flags & 0x7F00_FFFF != 0 || scale > Self::MAX_SCALE {
            return Err(Error::Bits);
        }
        let m = u128::from(bits[0] as u32)
            | u128::from(bits[1] as u32) << 32
            | u128::from(bits[2] as u32) << 64;
        Self::from_parts(flags >> 31 == 1, m, scale)
    }

    /// `true` when the value is zero (at any scale).
    #[must_use]
    pub const fn is_zero(&self) -> bool {
        self.m == 0
    }

    /// `Math.Abs`: the value without its sign; the scale is kept.
    #[must_use]
    pub const fn abs(&self) -> Decimal {
        Decimal {
            neg: false,
            m: self.m,
            s: self.s,
        }
    }

    /// `Math.Sign`: `-1`, `0` or `1`.
    #[must_use]
    pub const fn sign(&self) -> i32 {
        if self.m == 0 {
            0
        } else if self.neg {
            -1
        } else {
            1
        }
    }

    /// `decimal.IsPositive`: `true` for zero too, as in .NET (`false` only below zero). A zero has no sign in this type, so the `-0m`
    /// of .NET, for which .NET answers `false`, does not exist here.
    #[must_use]
    pub const fn is_positive(&self) -> bool {
        !self.neg
    }

    /// `decimal.IsInteger`: no fractional part (`1.00` is an integer, scale does not matter).
    #[must_use]
    pub fn is_integer(&self) -> bool {
        self.m.is_multiple_of(P10[self.s as usize])
    }

    /// `decimal.IsEvenInteger`: an integer divisible by 2 (zero is even).
    #[must_use]
    pub fn is_even_integer(&self) -> bool {
        self.is_integer() && (self.m / P10[self.s as usize]).is_multiple_of(2)
    }

    /// `decimal.IsOddInteger`: an integer that is not divisible by 2.
    #[must_use]
    pub fn is_odd_integer(&self) -> bool {
        self.is_integer() && (self.m / P10[self.s as usize]) % 2 == 1
    }

    /// `decimal.IsCanonical`: `true` at scale 0 and when the last digit of the mantissa is not 0, so `1.0` and `0.00` are not canonical
    /// and `10` and `1.5` are.
    #[must_use]
    pub const fn is_canonical(&self) -> bool {
        self.s == 0 || !self.m.is_multiple_of(10)
    }

    /// `Math.Min`: the smaller value; when both are equal, `other` (its scale is kept: `min(1.0, 1.00)` is `1.00`).
    #[must_use]
    pub fn min(&self, other: &Decimal) -> Decimal {
        if cmp(self, other).is_lt() {
            *self
        } else {
            *other
        }
    }

    /// `Math.Max`: the larger value; when both are equal, `self` (`max(1.0, 1.00)` is `1.0`).
    #[must_use]
    pub fn max(&self, other: &Decimal) -> Decimal {
        if cmp(self, other).is_ge() {
            *self
        } else {
            *other
        }
    }

    /// `Math.Clamp`: `self` limited to `lo..=hi`; the bound itself is returned when `self` is beyond it, `self` otherwise.
    ///
    /// # Errors
    ///
    /// [`Error::Range`] when `lo` is greater than `hi`.
    pub fn clamp(&self, lo: &Decimal, hi: &Decimal) -> Result {
        if cmp(lo, hi).is_gt() {
            return Err(Error::Range);
        }
        Ok(if cmp(self, lo).is_lt() {
            *lo
        } else if cmp(self, hi).is_gt() {
            *hi
        } else {
            *self
        })
    }

    /// `decimal.CopySign`: the magnitude of `self` with the sign of `sign`. A zero `sign` counts as positive here (no negative zero).
    #[must_use]
    pub fn copy_sign(&self, sign: &Decimal) -> Decimal {
        if self.neg == sign.neg {
            *self
        } else {
            -*self
        }
    }

    /// `decimal.MaxMagnitude`: the value farther from zero; on a tie, `self` unless it is negative.
    #[must_use]
    pub fn max_magnitude(&self, other: &Decimal) -> Decimal {
        match cmp(&self.abs(), &other.abs()) {
            std::cmp::Ordering::Greater => *self,
            std::cmp::Ordering::Less => *other,
            std::cmp::Ordering::Equal if self.neg => *other,
            std::cmp::Ordering::Equal => *self,
        }
    }

    /// `decimal.MinMagnitude`: the value closer to zero; on a tie, `self` when it is negative, `other` otherwise.
    #[must_use]
    pub fn min_magnitude(&self, other: &Decimal) -> Decimal {
        match cmp(&self.abs(), &other.abs()) {
            std::cmp::Ordering::Less => *self,
            std::cmp::Ordering::Greater => *other,
            std::cmp::Ordering::Equal if self.neg => *self,
            std::cmp::Ordering::Equal => *other,
        }
    }

    /// `self + rhs`, with the scale and rounding rules of .NET.
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] when the result does not fit.
    pub fn try_add(&self, rhs: &Decimal) -> Result {
        add_sub(self, rhs, false)
    }

    /// `self - rhs`.
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] when the result does not fit.
    pub fn try_sub(&self, rhs: &Decimal) -> Result {
        add_sub(self, rhs, true)
    }

    /// `self * rhs`: the scales add up, then the result is fitted (`1.50 * 2 == 3.00`).
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] when the result does not fit.
    pub fn try_mul(&self, rhs: &Decimal) -> Result {
        mul(self, rhs)
    }

    /// `self / rhs`, to the precision .NET gives, trailing zeros of the quotient removed.
    ///
    /// # Errors
    ///
    /// [`Error::DivideByZero`] when `rhs` is zero, [`Error::Overflow`] when the quotient does not fit.
    pub fn try_div(&self, rhs: &Decimal) -> Result {
        div(self, rhs)
    }

    /// `self % rhs`: the remainder has the sign of `self`. When `|self| < |rhs|` the result is `self` unchanged.
    ///
    /// # Errors
    ///
    /// [`Error::DivideByZero`] when `rhs` is zero.
    pub fn try_rem(&self, rhs: &Decimal) -> Result {
        rem(self, rhs)
    }

    /// Compares two values *as numbers*: scales and the sign of zero are ignored, so `1.5` and `1.50` are `Equal`.
    ///
    /// This is deliberately not `Ord`: `==` compares the scale too, and an `Ord` that disagrees with `Eq` is a bug
    /// waiting in every sorted collection.
    #[must_use]
    pub fn compare(&self, other: &Decimal) -> std::cmp::Ordering {
        cmp(self, other)
    }

    /// `Math.Round(self, decimals, mode)`. Nothing is added when `decimals >= scale`; the result scale is
    /// `min(decimals, scale)`.
    #[must_use]
    pub fn round(&self, decimals: u32, mode: MidpointRounding) -> Decimal {
        round(self, decimals, mode)
    }

    /// `Math.Truncate`: the integral part, towards zero, with scale 0.
    #[must_use]
    pub fn trunc(&self) -> Decimal {
        integral(self, 0)
    }

    /// `Math.Floor`: the largest integer not above the value, with scale 0.
    #[must_use]
    pub fn floor(&self) -> Decimal {
        integral(self, 1)
    }

    /// `Math.Ceiling`: the smallest integer not below the value, with scale 0.
    #[must_use]
    pub fn ceil(&self) -> Decimal {
        integral(self, 2)
    }

    /// The integral part as a signed integer: the value truncated towards zero. Always fits, a decimal has at most 96 bits.
    #[must_use]
    pub fn trunc_i128(&self) -> i128 {
        let magnitude = self.m / 10u128.pow(self.s);
        // 96 bits at most, so the cast cannot wrap
        #[allow(clippy::cast_possible_wrap)]
        if self.neg {
            -(magnitude as i128)
        } else {
            magnitude as i128
        }
    }

    /// `decimal.ToDouble` of .NET 10 and earlier: `(Low64 + High * 2^64) / 10^scale` computed in `double`, as the runtime does it,
    /// so that the two roundings of that formula are reproduced and not "corrected". It is not always the nearest double.
    ///
    /// A zero never keeps a sign in this type (see [`Decimal::from_parts`]), so `-0.0m` gives `0.0` where .NET gives `-0.0`.
    ///
    /// ```
    /// use netdecimal_core::Decimal;
    /// assert_eq!("1.5".parse::<Decimal>()?.to_f64(), 1.5);
    /// # Ok::<(), netdecimal_core::Error>(())
    /// ```
    #[must_use]
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    pub fn to_f64(&self) -> f64 {
        // 2^64 as the runtime holds it (the constant of oleaut32)
        const TWO_POW_64: f64 = 1.844_674_407_370_955_2e19;
        const POWERS: [f64; 29] = [
            1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15,
            1e16, 1e17, 1e18, 1e19, 1e20, 1e21, 1e22, 1e23, 1e24, 1e25, 1e26, 1e27, 1e28,
        ];
        let low = (self.m & u128::from(u64::MAX)) as u64;
        let high = (self.m >> 64) as u32;
        let value = (low as f64 + f64::from(high) * TWO_POW_64) / POWERS[self.s as usize];
        if self.neg {
            -value
        } else {
            value
        }
    }

    /// `decimal.ToDouble` of .NET 11 and later: the double nearest to the value (one rounding, half to even).
    ///
    /// ```
    /// use netdecimal_core::Decimal;
    /// assert_eq!("0.1".parse::<Decimal>()?.to_f64_exact(), 0.1);
    /// # Ok::<(), netdecimal_core::Error>(())
    /// ```
    #[must_use]
    pub fn to_f64_exact(&self) -> f64 {
        // `str::parse` is correctly rounded; a decimal's text is always a valid float literal.
        self.to_string().parse().unwrap_or(f64::NAN)
    }

    /// `decimal.ToSingle` of .NET 10 and earlier: [`Decimal::to_f64`] narrowed to `f32` (two roundings, as in .NET).
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn to_f32(&self) -> f32 {
        self.to_f64() as f32
    }

    /// `decimal.ToSingle` of .NET 11 and later: the `f32` nearest to the value, **one** rounding (half to even).
    ///
    /// Narrowing [`Decimal::to_f64_exact`] would round twice and miss when the double lands exactly between two floats:
    /// `16777217.0000000001` is above the midpoint of `16777216` and `16777218`, and .NET 11 rounds it up.
    ///
    /// ```
    /// use netdecimal_core::Decimal;
    /// assert_eq!("16777217.0000000001".parse::<Decimal>()?.to_f32_exact(), 16_777_218.0);
    /// # Ok::<(), netdecimal_core::Error>(())
    /// ```
    #[must_use]
    pub fn to_f32_exact(&self) -> f32 {
        // `str::parse` is correctly rounded; a decimal's text is always a valid float literal.
        self.to_string().parse().unwrap_or(f32::NAN)
    }

    /// The conversion `(decimal)double` of .NET 10 and earlier: the double rounded to 15 significant digits, half to even.
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] for NaN, infinities and values of 2^96 or more.
    pub fn from_f64(x: f64) -> Result {
        from_f64(x)
    }

    /// The conversion `(decimal)float` of .NET 10 and earlier: the float rounded to 7 significant digits, half to even.
    ///
    /// ```
    /// use netdecimal_core::Decimal;
    /// assert_eq!(Decimal::from_f32(0.1)?.to_string(), "0.1");
    /// assert_eq!(Decimal::from_f32(16_777_216.0)?.to_string(), "16777220");
    /// # Ok::<(), netdecimal_core::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] for NaN, infinities and values of 2^96 or more.
    pub fn from_f32(x: f32) -> Result {
        from_f32(x)
    }

    /// The conversion `(decimal)float` of .NET 11 and later: the exact value of the float, rounded to fit 28 decimals and 96 bits
    /// (the same as [`Decimal::from_f64_exact`] of the float widened to a double).
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] for NaN, infinities and values of 2^96 or more.
    pub fn from_f32_exact(x: f32) -> Result {
        from_f64_exact(f64::from(x))
    }

    /// The conversion `(decimal)double` of .NET 11 and later: the exact value of the double, rounded to fit 28 decimals
    /// and 96 bits.
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] for NaN, infinities and values of 2^96 or more.
    pub fn from_f64_exact(x: f64) -> Result {
        from_f64_exact(x)
    }
}

impl std::fmt::Display for Decimal {
    /// The .NET `ToString()` text: the scale is kept (`1.50`), no exponent, `-` for negatives.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.pad_integral(
            !self.neg,
            "",
            &to_string(&Decimal {
                neg: false,
                ..*self
            }),
        )
    }
}

impl std::str::FromStr for Decimal {
    type Err = Error;

    /// Parses the .NET `decimal.Parse` invariant syntax (optional sign, digits, optional fraction, optional exponent).
    ///
    /// # Errors
    ///
    /// [`Error::Format`] when the text is not a number, [`Error::Overflow`] when the value does not fit.
    fn from_str(text: &str) -> Result {
        parse(text)
    }
}

impl std::ops::Neg for Decimal {
    type Output = Decimal;

    /// `-self`. Never overflows (the range is symmetric); zero stays non-negative.
    fn neg(self) -> Decimal {
        Decimal {
            neg: !self.neg && self.m != 0,
            m: self.m,
            s: self.s,
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Error::Overflow => "value was either too large or too small for a Decimal",
            Error::DivideByZero => "attempted to divide by zero",
            Error::Range => "the lower bound is greater than the upper bound",
            Error::Format => "not a valid decimal number",
            Error::Bits => "Value was invalid.",
        })
    }
}

impl std::error::Error for Error {}

macro_rules! from_int {
    ($($t:ty),*) => {$(
        impl From<$t> for Decimal {
            fn from(v: $t) -> Decimal {
                // Every value of these types has at most 64 bits, so it always fits.
                Decimal { neg: v < 0 as $t, m: v.unsigned_abs() as u128, s: 0 }
            }
        }
    )*};
}
macro_rules! from_uint {
    ($($t:ty),*) => {$(
        impl From<$t> for Decimal {
            fn from(v: $t) -> Decimal {
                Decimal { neg: false, m: v as u128, s: 0 }
            }
        }
    )*};
}
from_int!(i8, i16, i32, i64);
from_uint!(u8, u16, u32, u64);

impl TryFrom<i128> for Decimal {
    type Error = Error;

    /// # Errors
    ///
    /// [`Error::Overflow`] when the integer needs more than 96 bits.
    fn try_from(v: i128) -> Result {
        from_i128(v)
    }
}

macro_rules! to_integer {
    ($($name:ident, $t:ty, $net:literal;)*) => {
        impl Decimal {
            $(
                #[doc = concat!("`decimal.", $net, "`: the value truncated towards zero as a `", stringify!($t), "`.")]
                ///
                /// # Errors
                ///
                /// [`Error::Overflow`] when the truncated value is outside the range of the type (.NET: `OverflowException`).
                pub fn $name(&self) -> Result<$t, Error> {
                    <$t>::try_from(self.trunc_i128()).map_err(|_| Error::Overflow)
                }
            )*
        }
    };
}

to_integer! {
    to_u8, u8, "ToByte";
    to_i8, i8, "ToSByte";
    to_i16, i16, "ToInt16";
    to_u16, u16, "ToUInt16";
    to_i32, i32, "ToInt32";
    to_u32, u32, "ToUInt32";
    to_i64, i64, "ToInt64";
    to_u64, u64, "ToUInt64";
}
