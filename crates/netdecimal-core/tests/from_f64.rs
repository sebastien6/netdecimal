//! `from_f64` is the `(decimal)double` cast of .NET up to .NET 10 (15 significant digits). The reference values below were produced by
//! the real runtime (.NET 6, 8 and 9 give the same text and scale); the properties hold for every bit pattern of a double.
use netdecimal_core::{Decimal, Error};
const LIM: u128 = 1 << 96;

use proptest::prelude::*;

fn text(x: f64) -> String {
    match Decimal::from_f64(x) {
        Ok(d) => format!("{}|{}", d, d.scale()),
        Err(Error::Overflow) => "overflow".to_string(),
        Err(e) => panic!("unexpected error {e:?}"),
    }
}

#[test]
fn values_recorded_from_dotnet() {
    let cases: &[(f64, &str)] = &[
        (0.1, "0.1|1"),
        (1.0 / 3.0, "0.333333333333333|15"),
        (1e-10, "0.0000000001|10"),
        (123_456_789.123_456_79, "123456789.123457|6"),
        (1e15, "1000000000000000|0"),
        (0.3, "0.3|1"),
        (2.5, "2.5|1"),
        (1e28, "10000000000000000000000000000|0"),
        (1e-28, "0.0000000000000000000000000001|28"),
        (1.5e-28, "0.0000000000000000000000000002|28"),
        (0.1 + 0.2, "0.3|1"),
        (100.0 / 3.0, "33.3333333333333|13"),
        (4.35, "4.35|2"),
        (1234567890123456789.0, "1234567890123460000|0"),
        (5e-29, "0|0"),
        (1e-29, "0|0"),
        (-0.1, "-0.1|1"),
        (-0.0, "0|0"),
        (0.0, "0|0"),
        (-1234.5, "-1234.5|1"),
        (1.0, "1|0"),
        (100.0, "100|0"),
        (0.5, "0.5|1"),
    ];
    for (x, want) in cases {
        assert_eq!(&text(*x), want, "from_f64({x:?})");
    }
}

/// 2^96 written exactly (Miri perturbs `powi` on purpose).
const TWO_96: f64 = 79_228_162_514_264_337_593_543_950_336.0;

#[test]
fn what_cannot_be_converted() {
    for x in [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        TWO_96,
        -(TWO_96),
        1e29,
        f64::MAX,
        f64::MIN,
    ] {
        assert_eq!(
            Decimal::from_f64(x),
            Err(Error::Overflow),
            "from_f64({x:?})"
        );
    }
    // the largest double below 2^96 still fits, after the rounding to 15 digits
    let below = f64::from_bits(TWO_96.to_bits() - 1);
    let d = Decimal::from_f64(below).expect("fits");
    assert!(d.mantissa() < LIM);
    // the smallest values: subnormals and tiny numbers are zero
    for x in [f64::MIN_POSITIVE, 5e-324, 1e-40, 1e-30] {
        assert_eq!(Decimal::from_f64(x), Ok(Decimal::ZERO), "from_f64({x:?})");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(100_000))]

    /// Every bit pattern: a valid value or an overflow, and an overflow only for NaN, infinities and 2^96 or more.
    #[test]
    fn any_double_gives_a_valid_value_or_overflow(bits in any::<u64>()) {
        let x = f64::from_bits(bits);
        match Decimal::from_f64(x) {
            Ok(d) => {
                prop_assert!(d.mantissa() < LIM && d.scale() <= 28);
                prop_assert!(!(d.is_negative() && d.mantissa() == 0), "negative zero");
                prop_assert_eq!(d.is_negative(), x < 0.0 && d.mantissa() != 0);
            }
            Err(Error::Overflow) => prop_assert!(!x.is_finite() || x.abs() >= TWO_96 / 2.0, "overflow for {x:?}"),
            Err(e) => prop_assert!(false, "unexpected {e:?}"),
        }
    }

    /// The sign is the only thing a negation changes.
    #[test]
    fn negation_is_symmetric(bits in any::<u64>()) {
        let x = f64::from_bits(bits);
        match (Decimal::from_f64(x), Decimal::from_f64(-x)) {
            (Ok(a), Ok(b)) => {
                prop_assert_eq!((a.mantissa(), a.scale()), (b.mantissa(), b.scale()));
                prop_assert!(a.mantissa() == 0 || a.is_negative() != b.is_negative(), "the sign must flip");
            }
            (Err(_), Err(_)) => {}
            other => prop_assert!(false, "asymmetric {other:?}"),
        }
    }

    /// The result is within half a unit of the 15th significant digit of the input (the relative error of a 15-digit rounding is at most 5e-15, plus about 2e-16 for the two conversions to and from `f64` in this test),
    /// and it has at most 15 significant digits when it has decimals.
    #[test]
    fn close_to_the_input_and_at_most_15_digits(f in 1.0f64..10.0, k in -12i32..27) {
        let x = f * 10f64.powi(k);
        let d = Decimal::from_f64(x).expect("in range");
        let back: f64 = d.to_string().parse().expect("a number");
        prop_assert!(((back - x) / x).abs() <= 5.3e-15, "{x:?} gave {} (rel {})", d.to_string(), ((back - x) / x).abs());
        let digits = d.mantissa().to_string().trim_start_matches('0').len();
        prop_assert!(d.scale() == 0 || digits <= 15, "{} has {digits} digits and scale {}", d.to_string(), d.scale());
    }
}
