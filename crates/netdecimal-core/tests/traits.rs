//! The standard traits: comparison, operators, `Sum`, `Product`, `Default`, `num-traits` and (feature `serde`) JSON.

use netdecimal_core::{Decimal, Error};
use num_traits::{One, Zero};
use proptest::prelude::*;
use std::cmp::Ordering;

fn d(text: &str) -> Decimal {
    text.parse().unwrap()
}

fn any_decimal() -> impl Strategy<Value = Decimal> {
    (any::<bool>(), 0u128..(1 << 96), 0u32..=28)
        .prop_map(|(n, m, s)| Decimal::from_parts(n, m, s).unwrap())
}

#[test]
fn default_is_zero() {
    assert_eq!(Decimal::default(), Decimal::ZERO);
    assert!(Decimal::zero().is_zero() && d("0.000").is_zero() && !d("0.001").is_zero());
    assert_eq!(Decimal::one(), Decimal::ONE);
}

#[test]
fn comparison_operators_follow_the_values() {
    assert!(d("1.5") < d("2") && d("-3") < d("-2.9") && d("10") > d("9.99"));
    assert!(Decimal::MIN < Decimal::MAX && d("-0.0000000000000000000000000001") < Decimal::ZERO);
    // the same number at two scales: ordered by scale, consistent with `==`
    assert!(d("1.0") < d("1.00") && d("1.0") != d("1.00"));
    assert_eq!(d("1.0").partial_cmp(&d("1.0")), Some(Ordering::Equal));
    assert_eq!(d("1.0").compare(&d("1.00")), Ordering::Equal); // the .NET CompareTo
}

#[test]
#[allow(clippy::op_ref)] // the reference operators are what is tested
fn operators_keep_the_dotnet_scales() {
    assert_eq!((d("1.50") * d("2")).to_string(), "3.00");
    assert_eq!((d("1.1") + d("2.25")).to_string(), "3.35");
    assert_eq!((d("1") / d("4")).to_string(), "0.25");
    assert_eq!((d("7.5") % d("2")).to_string(), "1.5");
    let mut x = d("10");
    x += d("0.5");
    x -= &d("1");
    x *= d("2");
    x /= d("4");
    x %= d("3");
    assert_eq!(x.to_string(), "1.75");
    assert_eq!(&d("1") + &d("2"), d("3"));
    assert_eq!(d("1") - &d("2"), d("-1"));
}

#[test]
#[should_panic(expected = "attempt to add a decimal")]
fn add_panics_on_overflow() {
    let _ = Decimal::MAX + Decimal::ONE;
}

#[test]
#[should_panic(expected = "attempt to divide a decimal")]
fn div_panics_on_zero() {
    let _ = Decimal::ONE / Decimal::ZERO;
}

#[test]
fn sum_and_product() {
    let v = [d("0.10"), d("0.20"), d("1")];
    assert_eq!(v.iter().sum::<Decimal>().to_string(), "1.30");
    assert_eq!(v.into_iter().product::<Decimal>().to_string(), "0.0200");
    assert_eq!(
        Vec::<Decimal>::new().into_iter().sum::<Decimal>(),
        Decimal::ZERO
    );
    assert_eq!(
        Vec::<Decimal>::new().iter().product::<Decimal>(),
        Decimal::ONE
    );
    assert_eq!(
        Decimal::try_sum([Decimal::MAX, Decimal::ONE]),
        Err(Error::Overflow)
    );
    assert_eq!(
        Decimal::try_product([Decimal::MAX, d("2")]),
        Err(Error::Overflow)
    );
    assert_eq!(Decimal::try_sum([d("1"), d("-1")]).unwrap(), Decimal::ZERO);
}

proptest! {
    #[test]
    fn operators_equal_the_try_methods(a in any_decimal(), b in any_decimal()) {
        if let Ok(r) = a.try_add(&b) { prop_assert_eq!(a + b, r); }
        if let Ok(r) = a.try_sub(&b) { prop_assert_eq!(a - b, r); }
        if let Ok(r) = a.try_mul(&b) { prop_assert_eq!(a * b, r); }
        if let Ok(r) = a.try_div(&b) { prop_assert_eq!(a / b, r); }
        if let Ok(r) = a.try_rem(&b) { prop_assert_eq!(a % b, r); }
    }

    #[test]
    fn order_is_total_and_agrees_with_eq(a in any_decimal(), b in any_decimal(), c in any_decimal()) {
        prop_assert_eq!(a.partial_cmp(&b) == Some(Ordering::Equal), a == b);
        prop_assert_eq!(a.partial_cmp(&b), b.partial_cmp(&a).map(Ordering::reverse));
        if a <= b && b <= c { prop_assert!(a <= c); }
        // never contradicts the numeric comparison
        if a.compare(&b) != Ordering::Equal { prop_assert_eq!(a.partial_cmp(&b), Some(a.compare(&b))); }
    }

    #[test]
    fn try_sum_is_a_fold_of_try_add(v in proptest::collection::vec(any_decimal(), 0..8)) {
        let folded = v.iter().try_fold(Decimal::ZERO, |x, y| x.try_add(y));
        prop_assert_eq!(Decimal::try_sum(v.iter().copied()), folded);
    }
}

#[cfg(feature = "serde")]
mod json {
    use super::*;

    #[test]
    fn serializes_as_a_string_with_the_scale() {
        assert_eq!(serde_json::to_string(&d("1.50")).unwrap(), "\"1.50\"");
        assert_eq!(
            serde_json::to_string(&d("-0.0000000000000000000000000001")).unwrap(),
            "\"-0.0000000000000000000000000001\""
        );
        assert_eq!(
            serde_json::to_string(&vec![d("1"), d("2.0")]).unwrap(),
            "[\"1\",\"2.0\"]"
        );
    }

    #[test]
    fn deserializes_a_string_or_an_integer() {
        let r = |t: &str| serde_json::from_str::<Decimal>(t);
        assert_eq!(r("\"1.50\"").unwrap().to_string(), "1.50");
        assert_eq!(r("\" 12 \"").ok(), " 12 ".parse().ok()); // the text rules are those of `FromStr`
        assert_eq!(r("42").unwrap().to_string(), "42");
        assert_eq!(r("-7").unwrap().to_string(), "-7");
        assert_eq!(
            r("18446744073709551615").unwrap().to_string(),
            "18446744073709551615"
        );
        assert!(r("\"abc\"").is_err());
        assert!(r("\"79228162514264337593543950336\"").is_err());
    }

    #[test]
    fn a_float_is_refused() {
        assert!(serde_json::from_str::<Decimal>("1.5").is_err());
        assert!(serde_json::from_str::<Decimal>("1e3").is_err());
        assert!(serde_json::from_str::<Decimal>("null").is_err());
    }

    proptest! {
        #[test]
        fn round_trip_keeps_value_and_scale(a in any_decimal()) {
            let back: Decimal = serde_json::from_str(&serde_json::to_string(&a).unwrap()).unwrap();
            prop_assert_eq!(back, a);
        }
    }
}
