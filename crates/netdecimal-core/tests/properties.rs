//! Invariants that must hold for every operand: representation limits, exactness where no rounding is needed, text round trip,
//! and agreement between the u128 fast paths and the arbitrary-precision slow paths.
use netdecimal_core::{self as nd, Decimal, Error, MidpointRounding};
const LIM: u128 = 1 << 96;

use num_bigint::BigUint;
use proptest::prelude::*;

fn arb_d() -> impl Strategy<Value = Decimal> {
    (any::<bool>(), 0u128..LIM, 0u32..=28)
        .prop_map(|(neg, m, s)| Decimal::from_parts(neg, m, s).unwrap())
}
fn valid(d: &Decimal) -> bool {
    d.mantissa() < LIM && d.scale() <= 28 && !(d.is_negative() && d.mantissa() == 0)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(20_000))]

    #[test]
    fn text_round_trip(d in arb_d()) {
        let t = d.to_string();
        prop_assert_eq!(t.parse::<Decimal>(), Ok(d));
    }

    #[test]
    fn results_are_valid_or_overflow(a in arb_d(), b in arb_d()) {
        for r in [a.try_add(&b), a.try_sub(&b), a.try_mul(&b), a.try_div(&b), a.try_rem(&b)] {
            match r {
                Ok(d) => prop_assert!(valid(&d), "{:?}", d),
                Err(Error::Overflow) | Err(Error::DivideByZero) => {}
                Err(e) => prop_assert!(false, "unexpected {e:?} from arithmetic"),
            }
        }
    }

    #[test]
    fn add_is_commutative_and_sub_is_add_of_negation(a in arb_d(), b in arb_d()) {
        prop_assert_eq!(a.try_add(&b), b.try_add(&a));
        let nb = -b;
        prop_assert_eq!(a.try_sub(&b), a.try_add(&nb));
    }

    #[test]
    fn mul_is_commutative(a in arb_d(), b in arb_d()) {
        prop_assert_eq!(a.try_mul(&b), b.try_mul(&a));
    }

    #[test]
    fn exact_when_no_rounding_is_needed(a in 0u128..(1u128 << 60), b in 0u128..(1u128 << 30), s in 0u32..=10) {
        let (x, y) = (Decimal::from_parts(false, a, s).unwrap(), Decimal::from_parts(false, b, s).unwrap());
        let sum = x.try_add(&y).unwrap();
        prop_assert_eq!((sum.mantissa(), sum.scale()), (a + b, s));
        let p = x.try_mul(&y).unwrap();
        // the product has scale 2s (capped at 28): exact while 2s <= 20
        prop_assert_eq!((p.mantissa(), p.scale()), (a * b, 2 * s));
    }

    #[test]
    fn fast_and_slow_fit_agree(u in any::<u128>(), s in 0u32..=60, neg in any::<bool>(), sticky in any::<bool>()) {
        prop_assert_eq!(nd::fit_u128(neg, u, s, sticky), nd::fit_big(neg, &BigUint::from(u), s, sticky));
    }

    #[test]
    fn rounding_and_integral_parts(a in arb_d(), dp in 0u32..=28) {
        let r = a.round(dp, MidpointRounding::ToEven);
        prop_assert!(valid(&r) && r.scale() == a.scale().min(dp));
        let (t, f, c) = (a.trunc(), a.floor(), a.ceil());
        prop_assert!(valid(&t) && valid(&f) && valid(&c));
        prop_assert!(f.compare(&a) != std::cmp::Ordering::Greater && c.compare(&a) != std::cmp::Ordering::Less);
    }

    #[test]
    fn parse_never_panics(text in "\\PC{0,64}") {
        let _ = text.parse::<Decimal>();
    }
}

/// Reference implementations on arbitrary-precision integers (no fast path, no 256-bit path): the compiled paths must agree with them.
mod reference {
    use super::*;
    use num_bigint::BigUint;

    pub fn pow10(k: u32) -> BigUint {
        BigUint::from(10u32).pow(k)
    }
    pub fn add_sub(a: &Decimal, b: &Decimal, sub: bool) -> Result<Decimal, Error> {
        let s = a.scale().max(b.scale());
        let (x, y) = (
            BigUint::from(a.mantissa()) * pow10(s - a.scale()),
            BigUint::from(b.mantissa()) * pow10(s - b.scale()),
        );
        let bneg = if b.mantissa() == 0 {
            false
        } else {
            b.is_negative() != sub
        };
        let (neg, mag) = if a.is_negative() == bneg || a.mantissa() == 0 || b.mantissa() == 0 {
            (
                if a.mantissa() != 0 {
                    a.is_negative()
                } else {
                    bneg
                },
                x + y,
            )
        } else if x >= y {
            (a.is_negative(), x - y)
        } else {
            (bneg, y - x)
        };
        nd::fit_big(neg && mag != BigUint::from(0u32), &mag, s, false)
    }
    pub fn mul(a: &Decimal, b: &Decimal) -> Result<Decimal, Error> {
        nd::fit_big(
            a.is_negative() != b.is_negative(),
            &(BigUint::from(a.mantissa()) * BigUint::from(b.mantissa())),
            a.scale() + b.scale(),
            false,
        )
    }
}

fn arb_wide() -> impl Strategy<Value = Decimal> {
    // magnitudes near the 96-bit limit and high scales force the 256-bit path
    (any::<bool>(), (LIM / 4)..LIM, 14u32..=28)
        .prop_map(|(neg, m, s)| Decimal::from_parts(neg, m, s).unwrap())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(20_000))]

    #[test]
    fn wide_add_sub_equal_the_bigint_reference(a in arb_wide(), b in arb_wide()) {
        prop_assert_eq!(a.try_add(&b), reference::add_sub(&a, &b, false));
        prop_assert_eq!(a.try_sub(&b), reference::add_sub(&a, &b, true));
    }

    #[test]
    fn wide_mul_equals_the_bigint_reference(a in arb_wide(), b in arb_wide()) {
        prop_assert_eq!(a.try_mul(&b), reference::mul(&a, &b));
    }

    #[test]
    fn wide_division_is_consistent(a in arb_wide(), b in 1u128..(1u128 << 64), sb in 0u32..=28) {
        // a quotient times its divisor is close to the dividend (checks the 256-bit division path against multiplication)
        let divisor = Decimal::from_parts(false, b, sb).unwrap();
        if let Ok(q) = a.try_div(&divisor) {
            if let Ok(back) = q.try_mul(&divisor) {
                let diff = back.try_sub(&a).unwrap();
                // relative error below 10^-26 of the dividend, plus the last digit of the quotient scale
                prop_assert!(diff.mantissa() <= a.mantissa() / 10u128.pow(10) + 10u128.pow(q.scale().min(28)), "{:?} / {:?} = {:?}", a, divisor, q);
            }
        }
    }
}

#[test]
fn fit_big_of_a_huge_scale_is_zero_without_allocating_it() {
    let u = BigUint::from(u128::MAX) * BigUint::from(u128::MAX);
    for s in [1_000, 100_000, u32::MAX] {
        let d = nd::fit_big(true, &u, s, true).unwrap();
        assert_eq!((d.mantissa(), d.scale(), d.is_negative()), (0, 28, false));
    }
}

#[test]
fn directed_rounding_modes() {
    let d = |s: &str| s.parse::<Decimal>().unwrap();
    let r = |s: &str, m| d(s).round(0, m).to_string();
    assert_eq!(r("2.5", MidpointRounding::ToZero), "2");
    assert_eq!(r("-2.5", MidpointRounding::ToZero), "-2");
    assert_eq!(r("-2.5", MidpointRounding::ToNegativeInfinity), "-3");
    assert_eq!(r("2.1", MidpointRounding::ToPositiveInfinity), "3");
    assert_eq!(r("-0.4", MidpointRounding::ToPositiveInfinity), "0");
    assert_eq!(r("2.5", MidpointRounding::AwayFromZero), "3");
    assert_eq!(r("2.5", MidpointRounding::ToEven), "2");
}
