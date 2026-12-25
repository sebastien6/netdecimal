//! Node binding of `netdecimal-core`. A decimal crosses the boundary as one `bigint`: the 96-bit magnitude, then the scale
//! (bits 96 to 103) and the sign (bit 104). No object is wrapped and nothing has a finalizer, so values are cheap and immutable.
//! All arithmetic lives in the core crate; `ts/index.ts` is the public API.
#![warn(missing_docs)]
// The exported functions are only reached from Node, so a test build sees them as unused.
#![cfg_attr(test, allow(dead_code))]
use napi::bindgen_prelude::{BigInt, Error, Result};
use napi_derive::napi;
use netdecimal_core::{Decimal, MidpointRounding};
use std::cmp::Ordering;

mod wire;

/// Turns a core error into a JavaScript error whose message is a code that `ts/errors.ts` maps to a class.
fn err(e: netdecimal_core::Error) -> Error {
    use netdecimal_core::Error as E;
    Error::from_reason(match e {
        E::Overflow => "ND_OVERFLOW",
        E::DivideByZero => "ND_DIVIDE_BY_ZERO",
        E::Range => "ND_RANGE",
        _ => "ND_FORMAT",
    })
}

pub(crate) fn pack(d: Decimal) -> BigInt {
    let m = d.mantissa();
    let high = (m >> 64) as u64 | u64::from(d.scale()) << 32 | u64::from(d.is_negative()) << 40;
    BigInt {
        sign_bit: false,
        words: vec![m as u64, high],
    }
}

pub(crate) fn unpack(b: &BigInt) -> Result<Decimal> {
    let low = b.words.first().copied().unwrap_or(0);
    let high = b.words.get(1).copied().unwrap_or(0);
    if b.sign_bit || b.words.len() > 2 || high >> 41 != 0 {
        return Err(Error::from_reason("ND_FORMAT"));
    }
    let m = u128::from(low) | u128::from(high & 0xFFFF_FFFF) << 64;
    Decimal::from_parts(high >> 40 != 0, m, ((high >> 32) & 0xFF) as u32).map_err(err)
}

fn out(r: netdecimal_core::Result) -> Result<BigInt> {
    r.map(pack).map_err(err)
}

/// Text to value, with the rules of `decimal.Parse` in the invariant culture.
#[napi]
pub fn parse(text: String) -> Result<BigInt> {
    out(text.parse::<Decimal>())
}

/// `decimal.TryParse` in the invariant culture (`NumberStyles.Number`): the value, or `null` where .NET returns false.
#[napi]
pub fn try_parse(text: String) -> Option<BigInt> {
    Decimal::try_parse(&text).map(pack)
}

/// The text of a value, all decimals kept.
#[napi]
pub fn format(a: BigInt) -> Result<String> {
    Ok(unpack(&a)?.to_string())
}

macro_rules! binary {
    ($(#[$doc:meta])* $name:ident, $method:ident) => {
        $(#[$doc])*
        #[napi]
        pub fn $name(a: BigInt, b: BigInt) -> Result<BigInt> {
            out(unpack(&a)?.$method(&unpack(&b)?))
        }
    };
}
binary!(
    /** `a + b`. */
    add,
    try_add
);
binary!(
    /** `a - b`. */
    sub,
    try_sub
);
binary!(
    /** `a * b`. */
    mul,
    try_mul
);
binary!(
    /** `a / b`. */
    div,
    try_div
);
binary!(
    /** `a % b`. */
    rem,
    try_rem
);

/// -1, 0 or 1; scale and the sign of zero are ignored.
#[napi]
pub fn compare(a: BigInt, b: BigInt) -> Result<i32> {
    Ok(match unpack(&a)?.compare(&unpack(&b)?) {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    })
}

/// Unary minus.
#[napi]
pub fn negate(a: BigInt) -> Result<BigInt> {
    Ok(pack(-unpack(&a)?))
}

/// `Math.Round`; `decimals` is checked by the caller to be 0 to 28.
#[napi]
pub fn round(a: BigInt, decimals: u32, away_from_zero: bool) -> Result<BigInt> {
    let mode = if away_from_zero {
        MidpointRounding::AwayFromZero
    } else {
        MidpointRounding::ToEven
    };
    Ok(pack(unpack(&a)?.round(decimals, mode)))
}

/// `Math.Truncate` (0), `Math.Floor` (1) or `Math.Ceiling` (2).
#[napi]
pub fn integral(a: BigInt, mode: u32) -> Result<BigInt> {
    let d = unpack(&a)?;
    Ok(pack(match mode {
        0 => d.trunc(),
        1 => d.floor(),
        _ => d.ceil(),
    }))
}

/// `Math.Sign`: -1, 0 or 1.
#[napi]
pub fn sign(a: BigInt) -> Result<i32> {
    Ok(unpack(&a)?.sign())
}

/// The predicates of `System.Decimal`: 0 `IsInteger`, 1 `IsNegative`, 2 `IsPositive`, 3 `IsEvenInteger`, 4 `IsOddInteger`, 5 `IsCanonical`.
#[napi]
pub fn test(a: BigInt, kind: u32) -> Result<bool> {
    let d = unpack(&a)?;
    Ok(match kind {
        0 => d.is_integer(),
        1 => d.is_negative(),
        2 => d.is_positive(),
        3 => d.is_even_integer(),
        4 => d.is_odd_integer(),
        5 => d.is_canonical(),
        _ => return Err(Error::from_reason("ND_FORMAT")),
    })
}

/// The functions that pick one of two values: 0 `Math.Min`, 1 `Math.Max`, 2 `MinMagnitude`, 3 `MaxMagnitude`, 4 `CopySign`.
#[napi]
pub fn pick(op: u32, a: BigInt, b: BigInt) -> Result<BigInt> {
    let (x, y) = (unpack(&a)?, unpack(&b)?);
    Ok(pack(match op {
        0 => x.min(&y),
        1 => x.max(&y),
        2 => x.min_magnitude(&y),
        3 => x.max_magnitude(&y),
        4 => x.copy_sign(&y),
        _ => return Err(Error::from_reason("ND_FORMAT")),
    }))
}

/// `Math.Clamp`; `ND_RANGE` when `low` is above `high`.
#[napi]
pub fn clamp(a: BigInt, low: BigInt, high: BigInt) -> Result<BigInt> {
    out(unpack(&a)?.clamp(&unpack(&low)?, &unpack(&high)?))
}

/// The value truncated towards zero as an integer of `bits` (8, 16, 32 or 64), signed or not: `decimal.ToByte` and the others.
/// Overflow when it does not fit. The caller turns the result into a `number` or keeps the `bigint`.
#[napi]
pub fn to_integer(a: BigInt, bits: u32, signed: bool) -> Result<BigInt> {
    let d = unpack(&a)?;
    let value: i128 = match (bits, signed) {
        (8, false) => d.to_u8().map(i128::from),
        (8, true) => d.to_i8().map(i128::from),
        (16, false) => d.to_u16().map(i128::from),
        (16, true) => d.to_i16().map(i128::from),
        (32, false) => d.to_u32().map(i128::from),
        (32, true) => d.to_i32().map(i128::from),
        (64, false) => d.to_u64().map(i128::from),
        (64, true) => d.to_i64().map(i128::from),
        _ => return Err(Error::from_reason("ND_FORMAT")),
    }
    .map_err(err)?;
    Ok(BigInt::from(value))
}

/// `decimal.ToDouble`: the formula of .NET 10 and earlier, or with `exact` the nearest double (.NET 11 and later).
#[napi]
pub fn to_double(a: BigInt, exact: bool) -> Result<f64> {
    let d = unpack(&a)?;
    Ok(if exact { d.to_f64_exact() } else { d.to_f64() })
}

/// `decimal.ToSingle`: the double narrowed to 32 bits (.NET 10 and earlier), or with `exact` the nearest float32 (.NET 11 and later), returned as the double it is.
#[napi]
pub fn to_single(a: BigInt, exact: bool) -> Result<f64> {
    let d = unpack(&a)?;
    Ok(f64::from(if exact { d.to_f32_exact() } else { d.to_f32() }))
}

/// The `(decimal)double` cast: `exact` is the behaviour of .NET 11 and later.
#[napi]
pub fn from_double(x: f64, exact: bool) -> Result<BigInt> {
    out(if exact {
        Decimal::from_f64_exact(x)
    } else {
        Decimal::from_f64(x)
    })
}

/// The `(decimal)float` cast: the number is narrowed to 32 bits first; `exact` is the behaviour of .NET 11 and later.
#[napi]
#[allow(clippy::cast_possible_truncation)]
pub fn from_single(x: f64, exact: bool) -> Result<BigInt> {
    let x = x as f32;
    out(if exact {
        Decimal::from_f32_exact(x)
    } else {
        Decimal::from_f32(x)
    })
}

fn sum(values: &[BigInt]) -> Result<Decimal> {
    values.iter().try_fold(Decimal::ZERO, |acc, v| {
        acc.try_add(&unpack(v)?).map_err(err)
    })
}

/// Left-to-right sum, every partial sum fitted.
#[napi]
pub fn total(values: Vec<BigInt>) -> Result<BigInt> {
    Ok(pack(sum(&values)?))
}

/// The sum divided by the count; the caller refuses an empty list.
#[napi]
pub fn mean(values: Vec<BigInt>) -> Result<BigInt> {
    let count = Decimal::try_from(values.len() as i128).map_err(err)?;
    out(sum(&values)?.try_div(&count))
}

/// Dot product; the caller checks that the lengths are equal.
#[napi]
pub fn dot(xs: Vec<BigInt>, ys: Vec<BigInt>) -> Result<BigInt> {
    let mut acc = Decimal::ZERO;
    for (x, y) in xs.iter().zip(&ys) {
        let p = unpack(x)?.try_mul(&unpack(y)?).map_err(err)?;
        acc = acc.try_add(&p).map_err(err)?;
    }
    Ok(pack(acc))
}

//! Node binding of `netdecimal-core`. A decimal crosses the boundary as one `bigint`: the 96-bit magnitude, then the scale
//! (bits 96 to 103) and the sign (bit 104). No object is wrapped and nothing has a finalizer, so values are cheap and immutable.
//! All arithmetic lives in the core crate; `ts/index.ts` is the public API.
#![warn(missing_docs)]
// The exported functions are only reached from Node, so a test build sees them as unused.
#![cfg_attr(test, allow(dead_code))]
use napi::bindgen_prelude::{BigInt, Error, Result};
use napi_derive::napi;
use netdecimal_core::{Decimal, MidpointRounding};
use std::cmp::Ordering;

mod wire;

/// Turns a core error into a JavaScript error whose message is a code that `ts/errors.ts` maps to a class.
fn err(e: netdecimal_core::Error) -> Error {
    use netdecimal_core::Error as E;
    Error::from_reason(match e {
        E::Overflow => "ND_OVERFLOW",
        E::DivideByZero => "ND_DIVIDE_BY_ZERO",
        E::Range => "ND_RANGE",
        _ => "ND_FORMAT",
    })
}

pub(crate) fn pack(d: Decimal) -> BigInt {
    let m = d.mantissa();
    let high = (m >> 64) as u64 | u64::from(d.scale()) << 32 | u64::from(d.is_negative()) << 40;
    BigInt {
        sign_bit: false,
        words: vec![m as u64, high],
    }
}

pub(crate) fn unpack(b: &BigInt) -> Result<Decimal> {
    let low = b.words.first().copied().unwrap_or(0);
    let high = b.words.get(1).copied().unwrap_or(0);
    if b.sign_bit || b.words.len() > 2 || high >> 41 != 0 {
        return Err(Error::from_reason("ND_FORMAT"));
    }
    let m = u128::from(low) | u128::from(high & 0xFFFF_FFFF) << 64;
    Decimal::from_parts(high >> 40 != 0, m, ((high >> 32) & 0xFF) as u32).map_err(err)
}

fn out(r: netdecimal_core::Result) -> Result<BigInt> {
    r.map(pack).map_err(err)
}

/// Text to value, with the rules of `decimal.Parse` in the invariant culture.
#[napi]
pub fn parse(text: String) -> Result<BigInt> {
    out(text.parse::<Decimal>())
}

/// `decimal.TryParse` in the invariant culture (`NumberStyles.Number`): the value, or `null` where .NET returns false.
#[napi]
pub fn try_parse(text: String) -> Option<BigInt> {
    Decimal::try_parse(&text).map(pack)
}

/// The text of a value, all decimals kept.
#[napi]
pub fn format(a: BigInt) -> Result<String> {
    Ok(unpack(&a)?.to_string())
}

macro_rules! binary {
    ($(#[$doc:meta])* $name:ident, $method:ident) => {
        $(#[$doc])*
        #[napi]
        pub fn $name(a: BigInt, b: BigInt) -> Result<BigInt> {
            out(unpack(&a)?.$method(&unpack(&b)?))
        }
    };
}
binary!(
    /** `a + b`. */
    add,
    try_add
);
binary!(
    /** `a - b`. */
    sub,
    try_sub
);
binary!(
    /** `a * b`. */
    mul,
    try_mul
);
binary!(
    /** `a / b`. */
    div,
    try_div
);
binary!(
    /** `a % b`. */
    rem,
    try_rem
);

/// -1, 0 or 1; scale and the sign of zero are ignored.
#[napi]
pub fn compare(a: BigInt, b: BigInt) -> Result<i32> {
    Ok(match unpack(&a)?.compare(&unpack(&b)?) {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    })
}

/// Unary minus.
#[napi]
pub fn negate(a: BigInt) -> Result<BigInt> {
    Ok(pack(-unpack(&a)?))
}

/// `Math.Round`; `decimals` is checked by the caller to be 0 to 28.
#[napi]
pub fn round(a: BigInt, decimals: u32, away_from_zero: bool) -> Result<BigInt> {
    let mode = if away_from_zero {
        MidpointRounding::AwayFromZero
    } else {
        MidpointRounding::ToEven
    };
    Ok(pack(unpack(&a)?.round(decimals, mode)))
}

/// `Math.Truncate` (0), `Math.Floor` (1) or `Math.Ceiling` (2).
#[napi]
pub fn integral(a: BigInt, mode: u32) -> Result<BigInt> {
    let d = unpack(&a)?;
    Ok(pack(match mode {
        0 => d.trunc(),
        1 => d.floor(),
        _ => d.ceil(),
    }))
}

/// `Math.Sign`: -1, 0 or 1.
#[napi]
pub fn sign(a: BigInt) -> Result<i32> {
    Ok(unpack(&a)?.sign())
}

/// The predicates of `System.Decimal`: 0 `IsInteger`, 1 `IsNegative`, 2 `IsPositive`, 3 `IsEvenInteger`, 4 `IsOddInteger`, 5 `IsCanonical`.
#[napi]
pub fn test(a: BigInt, kind: u32) -> Result<bool> {
    let d = unpack(&a)?;
    Ok(match kind {
        0 => d.is_integer(),
        1 => d.is_negative(),
        2 => d.is_positive(),
        3 => d.is_even_integer(),
        4 => d.is_odd_integer(),
        5 => d.is_canonical(),
        _ => return Err(Error::from_reason("ND_FORMAT")),
    })
}

/// The functions that pick one of two values: 0 `Math.Min`, 1 `Math.Max`, 2 `MinMagnitude`, 3 `MaxMagnitude`, 4 `CopySign`.
#[napi]
pub fn pick(op: u32, a: BigInt, b: BigInt) -> Result<BigInt> {
    let (x, y) = (unpack(&a)?, unpack(&b)?);
    Ok(pack(match op {
        0 => x.min(&y),
        1 => x.max(&y),
        2 => x.min_magnitude(&y),
        3 => x.max_magnitude(&y),
        4 => x.copy_sign(&y),
        _ => return Err(Error::from_reason("ND_FORMAT")),
    }))
}

/// `Math.Clamp`; `ND_RANGE` when `low` is above `high`.
#[napi]
pub fn clamp(a: BigInt, low: BigInt, high: BigInt) -> Result<BigInt> {
    out(unpack(&a)?.clamp(&unpack(&low)?, &unpack(&high)?))
}

/// The value truncated towards zero as an integer of `bits` (8, 16, 32 or 64), signed or not: `decimal.ToByte` and the others.
/// Overflow when it does not fit. The caller turns the result into a `number` or keeps the `bigint`.
#[napi]
pub fn to_integer(a: BigInt, bits: u32, signed: bool) -> Result<BigInt> {
    let d = unpack(&a)?;
    let value: i128 = match (bits, signed) {
        (8, false) => d.to_u8().map(i128::from),
        (8, true) => d.to_i8().map(i128::from),
        (16, false) => d.to_u16().map(i128::from),
        (16, true) => d.to_i16().map(i128::from),
        (32, false) => d.to_u32().map(i128::from),
        (32, true) => d.to_i32().map(i128::from),
        (64, false) => d.to_u64().map(i128::from),
        (64, true) => d.to_i64().map(i128::from),
        _ => return Err(Error::from_reason("ND_FORMAT")),
    }
    .map_err(err)?;
    Ok(BigInt::from(value))
}

/// `decimal.ToDouble`: the formula of .NET 10 and earlier, or with `exact` the nearest double (.NET 11 and later).
#[napi]
pub fn to_double(a: BigInt, exact: bool) -> Result<f64> {
    let d = unpack(&a)?;
    Ok(if exact { d.to_f64_exact() } else { d.to_f64() })
}

/// `decimal.ToSingle`: the double narrowed to 32 bits (.NET 10 and earlier), or with `exact` the nearest float32 (.NET 11 and later), returned as the double it is.
#[napi]
pub fn to_single(a: BigInt, exact: bool) -> Result<f64> {
    let d = unpack(&a)?;
    Ok(f64::from(if exact { d.to_f32_exact() } else { d.to_f32() }))
}

/// The `(decimal)double` cast: `exact` is the behaviour of .NET 11 and later.
#[napi]
pub fn from_double(x: f64, exact: bool) -> Result<BigInt> {
    out(if exact {
        Decimal::from_f64_exact(x)
    } else {
        Decimal::from_f64(x)
    })
}

/// The `(decimal)float` cast: the number is narrowed to 32 bits first; `exact` is the behaviour of .NET 11 and later.
#[napi]
#[allow(clippy::cast_possible_truncation)]
pub fn from_single(x: f64, exact: bool) -> Result<BigInt> {
    let x = x as f32;
    out(if exact {
        Decimal::from_f32_exact(x)
    } else {
        Decimal::from_f32(x)
    })
}

fn sum(values: &[BigInt]) -> Result<Decimal> {
    values.iter().try_fold(Decimal::ZERO, |acc, v| {
        acc.try_add(&unpack(v)?).map_err(err)
    })
}

/// Left-to-right sum, every partial sum fitted.
#[napi]
pub fn total(values: Vec<BigInt>) -> Result<BigInt> {
    Ok(pack(sum(&values)?))
}

/// The sum divided by the count; the caller refuses an empty list.
#[napi]
pub fn mean(values: Vec<BigInt>) -> Result<BigInt> {
    let count = Decimal::try_from(values.len() as i128).map_err(err)?;
    out(sum(&values)?.try_div(&count))
}

/// Dot product; the caller checks that the lengths are equal.
#[napi]
pub fn dot(xs: Vec<BigInt>, ys: Vec<BigInt>) -> Result<BigInt> {
    let mut acc = Decimal::ZERO;
    for (x, y) in xs.iter().zip(&ys) {
        let p = unpack(x)?.try_mul(&unpack(y)?).map_err(err)?;
        acc = acc.try_add(&p).map_err(err)?;
    }
    Ok(pack(acc))
}

use napi::bindgen_prelude::{
    BigInt, BigUint64Array, Error, Result,
};

fn unpack_pair(low: u64, high: u64) -> Result<Decimal> {
    if high >> 41 != 0 {
        return Err(Error::from_reason("ND_FORMAT"));
    }

    let mantissa =
        u128::from(low) |
        (u128::from(high & 0xFFFF_FFFF) << 64);

    Decimal::from_parts(
        high >> 40 != 0,
        mantissa,
        ((high >> 32) & 0xFF) as u32,
    )
    .map_err(err)
}

fn unpack_many(words: &[u64]) -> Result<Vec<Decimal>> {
    if words.len() % 2 != 0 {
        return Err(Error::from_reason("ND_FORMAT"));
    }

    words
        .chunks_exact(2)
        .map(|w| unpack_pair(w[0], w[1]))
        .collect()
}

fn binary_many(
    xs: BigUint64Array,
    ys: BigUint64Array,
    op: u32,
) -> Result<BigUint64Array> {
    let a = unpack_many(&xs.to_vec())?;
    let b = unpack_many(&ys.to_vec())?;

    if a.len() != b.len() {
        return Err(Error::from_reason("ND_RANGE"));
    }

    let mut output = Vec::with_capacity(a.len() * 2);

    for (x, y) in a.iter().zip(&b) {
        let result = match op {
            0 => x.try_add(y),
            1 => x.try_sub(y),
            2 => x.try_mul(y),
            3 => x.try_div(y),
            4 => x.try_rem(y),
            _ => return Err(Error::from_reason("ND_FORMAT")),
        }
        .map_err(err)?;

        let m = result.mantissa();

        output.push(m as u64);
        output.push(
            (m >> 64) as u64
                | (u64::from(result.scale()) << 32)
                | (u64::from(result.is_negative()) << 40),
        );
    }

    Ok(BigUint64Array::new(output))
}

#[napi]
pub fn add_many(xs: BigUint64Array, ys: BigUint64Array)
    -> Result<BigUint64Array>
{
    binary_many(xs, ys, 0)
}

#[napi]
pub fn sub_many(xs: BigUint64Array, ys: BigUint64Array)
    -> Result<BigUint64Array>
{
    binary_many(xs, ys, 1)
}

#[napi]
pub fn mul_many(xs: BigUint64Array, ys: BigUint64Array)
    -> Result<BigUint64Array>
{
    binary_many(xs, ys, 2)
}

#[napi]
pub fn div_many(xs: BigUint64Array, ys: BigUint64Array)
    -> Result<BigUint64Array>
{
    binary_many(xs, ys, 3)
}

#[napi]
pub fn rem_many(xs: BigUint64Array, ys: BigUint64Array)
    -> Result<BigUint64Array>
{
    binary_many(xs, ys, 4)
}
