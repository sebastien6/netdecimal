//! A minimal 256-bit unsigned integer in safe Rust.
//!
//! Operands of at most 96 bits scaled by up to `10^28` need up to 190 bits, which does not fit in `u128`. This type covers that range
//! without allocation (the arbitrary-precision `BigUint` is only used for the rare cases above 256 bits).

const MASK: u128 = u64::MAX as u128;

/// An unsigned 256-bit integer: `hi * 2^128 + lo`. The derived order compares `hi` first, then `lo`, which is the numeric order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct U256 {
    /// The upper 128 bits.
    pub hi: u128,
    /// The lower 128 bits.
    pub lo: u128,
}

impl U256 {
    /// The value 0.
    pub const ZERO: U256 = U256 { hi: 0, lo: 0 };

    /// Widens a `u128`.
    pub const fn from_u128(v: u128) -> Self {
        U256 { hi: 0, lo: v }
    }

    /// The exact product of two `u128` values.
    pub fn mul(a: u128, b: u128) -> Self {
        let (a0, a1) = (a & MASK, a >> 64);
        let (b0, b1) = (b & MASK, b >> 64);
        let p00 = a0 * b0;
        let p01 = a0 * b1;
        let p10 = a1 * b0;
        let p11 = a1 * b1;
        let mid = (p00 >> 64) + (p01 & MASK) + (p10 & MASK); // below 3 * 2^64: no overflow
        let lo = (p00 & MASK) | ((mid & MASK) << 64);
        let hi = p11 + (p01 >> 64) + (p10 >> 64) + (mid >> 64);
        U256 { hi, lo }
    }

    /// `self + o`, or `None` when the sum needs more than 256 bits.
    pub fn checked_add(self, o: U256) -> Option<U256> {
        let (lo, carry) = self.lo.overflowing_add(o.lo);
        let hi = self.hi.checked_add(o.hi)?.checked_add(u128::from(carry))?;
        Some(U256 { hi, lo })
    }

    /// `self - o`; the caller guarantees `self >= o`.
    pub fn sub(self, o: U256) -> U256 {
        debug_assert!(self >= o);
        let (lo, borrow) = self.lo.overflowing_sub(o.lo);
        U256 {
            hi: self.hi.wrapping_sub(o.hi).wrapping_sub(u128::from(borrow)),
            lo,
        }
    }

    /// `self * 2`, or `None` when the result needs more than 256 bits.
    pub fn checked_shl1(self) -> Option<U256> {
        if self.hi >> 127 != 0 {
            return None;
        }
        Some(U256 {
            hi: (self.hi << 1) | (self.lo >> 127),
            lo: self.lo << 1,
        })
    }

    /// `true` for zero.
    pub fn is_zero(self) -> bool {
        self.hi == 0 && self.lo == 0
    }

    /// `true` when the lowest bit is set.
    pub fn is_odd(self) -> bool {
        self.lo & 1 == 1
    }

    /// The value as a `u128`, if it fits.
    pub fn to_u128(self) -> Option<u128> {
        (self.hi == 0).then_some(self.lo)
    }

    /// Splits into eight 32-bit limbs, least significant first.
    fn limbs(self) -> [u32; 8] {
        let mut out = [0u32; 8];
        for (i, o) in out.iter_mut().enumerate() {
            let src = if i < 4 { self.lo } else { self.hi };
            *o = (src >> (32 * (i % 4))) as u32;
        }
        out
    }

    /// Rebuilds a value from eight 32-bit limbs, least significant first.
    fn from_limbs(l: &[u32; 8]) -> Self {
        let pack = |s: &[u32]| {
            s.iter()
                .rev()
                .fold(0u128, |acc, &x| (acc << 32) | u128::from(x))
        };
        U256 {
            hi: pack(&l[4..]),
            lo: pack(&l[..4]),
        }
    }

    /// Quotient and remainder of the division by a non-zero 128-bit divisor (Knuth's algorithm D on 32-bit limbs).
    pub fn divrem_u128(self, d: u128) -> (U256, u128) {
        debug_assert!(d != 0);
        if let Ok(d64) = u64::try_from(d) {
            let (q, r) = self.divrem_u64(d64);
            return (q, u128::from(r));
        }
        let vl = U256::from_u128(d).limbs();
        let n = 4 - (d.leading_zeros() / 32) as usize; // number of significant divisor limbs (3 or 4)
        let shift = vl[n - 1].leading_zeros();
        // Normalise: shift both operands left so the top divisor limb has its high bit set.
        let v: [u32; 5] = shl_limbs(&vl[..n], shift);
        let u: [u32; 9] = shl_limbs(&self.limbs(), shift);
        let mut u = u;
        let mut q = [0u32; 8];
        let (b, top) = (1u64 << 32, u64::from(v[n - 1]));
        for j in (0..=(8 - n)).rev() {
            let num = (u64::from(u[j + n]) << 32) | u64::from(u[j + n - 1]);
            let mut qhat = num / top;
            let mut rhat = num % top;
            while qhat >= b || qhat * u64::from(v[n - 2]) > ((rhat << 32) | u64::from(u[j + n - 2]))
            {
                qhat -= 1;
                rhat += top;
                if rhat >= b {
                    break;
                }
            }
            // Multiply and subtract qhat * v from u[j..=j+n].
            let (mut borrow, mut carry) = (0i64, 0u64);
            for i in 0..n {
                let p = qhat * u64::from(v[i]) + carry;
                carry = p >> 32;
                let sub = i64::from(u[i + j]) - borrow - i64::from(p as u32);
                u[i + j] = sub as u32;
                borrow = i64::from(sub < 0);
            }
            let sub = i64::from(u[j + n]) - borrow - carry as i64;
            u[j + n] = sub as u32;
            if sub < 0 {
                // qhat was one too large: add the divisor back.
                qhat -= 1;
                let mut c = 0u64;
                for i in 0..n {
                    let s = u64::from(u[i + j]) + u64::from(v[i]) + c;
                    u[i + j] = s as u32;
                    c = s >> 32;
                }
                u[j + n] = u[j + n].wrapping_add(c as u32);
            }
            q[j] = qhat as u32;
        }
        // Un-normalise the remainder (the low n limbs of u).
        let mut r = 0u128;
        for i in (0..n).rev() {
            let limb = if shift == 0 {
                u[i]
            } else {
                (u[i] >> shift) | (u[i + 1] << (32 - shift))
            };
            r = (r << 32) | u128::from(limb);
        }
        (U256::from_limbs(&q), r)
    }

    /// Quotient and remainder of the division by a non-zero 64-bit divisor.
    pub fn divrem_u64(self, d: u64) -> (U256, u64) {
        debug_assert!(d != 0);
        let d = u128::from(d);
        if self.hi == 0 {
            return (U256::from_u128(self.lo / d), (self.lo % d) as u64);
        }
        let limbs = [self.hi >> 64, self.hi & MASK, self.lo >> 64, self.lo & MASK];
        let mut q = [0u128; 4];
        let mut rem: u128 = 0;
        for (i, limb) in limbs.iter().enumerate() {
            let cur = (rem << 64) | limb; // rem < d < 2^64, so no overflow
            q[i] = cur / d;
            rem = cur % d;
        }
        (
            U256 {
                hi: (q[0] << 64) | q[1],
                lo: (q[2] << 64) | q[3],
            },
            rem as u64,
        )
    }
}

/// Shifts the limbs of `x` left by `shift` (< 32) bits into an array one limb longer (`N` must be `x.len() + 1`).
fn shl_limbs<const N: usize>(x: &[u32], shift: u32) -> [u32; N] {
    let mut out = [0u32; N];
    for i in 0..x.len() {
        let w = u64::from(x[i]) << shift;
        out[i] |= w as u32;
        out[i + 1] |= (w >> 32) as u32;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use num_bigint::BigUint;

    fn big(v: U256) -> BigUint {
        (BigUint::from(v.hi) << 128u32) + BigUint::from(v.lo)
    }

    #[test]
    fn mul_matches_bigint() {
        for (a, b) in [
            (u128::MAX, u128::MAX),
            (1 << 100, 3),
            (0, 5),
            (u128::MAX, 2),
            ((1 << 64) - 1, (1 << 64) + 1),
        ] {
            assert_eq!(big(U256::mul(a, b)), BigUint::from(a) * BigUint::from(b));
        }
    }

    #[test]
    fn divrem_matches_bigint() {
        let x = U256::mul(u128::MAX, 0xdead_beef_1234_5678_9abc_def0);
        for d in [1u64, 3, 10, 10_000_000_000_000_000_000, u64::MAX] {
            let (q, r) = x.divrem_u64(d);
            assert_eq!(big(q) * BigUint::from(d) + BigUint::from(r), big(x));
            assert!(r < d);
        }
    }

    #[test]
    fn divrem_u128_matches_bigint() {
        let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut next = || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        for _ in 0..20000 {
            let n = U256 {
                hi: (u128::from(next()) << 64 | u128::from(next())) >> (next() % 128),
                lo: u128::from(next()) << 64 | u128::from(next()),
            };
            let d = (u128::from(next()) << 64 | u128::from(next())) >> (next() % 127);
            if d == 0 {
                continue;
            }
            let (q, r) = n.divrem_u128(d);
            assert!(r < d);
            assert_eq!(big(q) * BigUint::from(d) + BigUint::from(r), big(n));
        }
    }
}
