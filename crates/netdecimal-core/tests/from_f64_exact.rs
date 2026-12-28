//! `from_f64_exact` is the `(decimal)double` cast of .NET 11 and later (the exact value). The reference values were produced by the
//! real runtime (.NET 11); the 10,000,000-case comparison lives in netdecimal-bench (`tools/live_oracle`).
use netdecimal_core::{Decimal, Error};
const LIM: u128 = 1 << 96;

use proptest::prelude::*;

fn text(x: f64) -> String {
    match Decimal::from_f64_exact(x) {
        Ok(d) => format!("{}|{}", d, d.scale()),
        Err(Error::Overflow) => "overflow".to_string(),
        Err(e) => panic!("unexpected error {e:?}"),
    }
}

#[test]
fn values_recorded_from_dotnet() {
    let cases: &[(f64, &str)] = &[
        (0.1, "0.1000000000000000055511151231|28"),
        (1.0 / 3.0, "0.3333333333333333148296162562|28"),
        (4.35, "4.3499999999999996447286321199|28"),
        (0.5, "0.5|1"),
        (-2.5, "-2.5|1"),
        (100.0, "100|0"),
        (1e22, "10000000000000000000000|0"),
        (1e-28, "0.0000000000000000000000000001|28"),
        (1e-10, "0.0000000001000000000000000036|28"),
        (0.0, "0|0"),
        (-0.0, "0|0"),
        (5e-324, "0|0"),
        (-2.5e-29, "0|0"),
        (1e28, "9999999999999999583119736832|0"),
    ];
    for (x, want) in cases {
        assert_eq!(&text(*x), want, "from_f64_exact({x:?})");
    }
}

#[test]
fn what_cannot_be_converted() {
    for x in [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        79_228_162_514_264_337_593_543_950_336.0,
        1e29,
        f64::MAX,
        f64::MIN,
    ] {
        assert_eq!(
            Decimal::from_f64_exact(x),
            Err(Error::Overflow),
            "from_f64_exact({x:?})"
        );
    }
}

proptest! {
    #[test]
    fn any_double_gives_a_valid_value_or_overflow(bits in any::<u64>()) {
        let x = f64::from_bits(bits);
        match Decimal::from_f64_exact(x) {
            Ok(d) => {
                prop_assert!(d.mantissa() < LIM && d.scale() <= 28);
                prop_assert!(!(d.is_negative() && d.mantissa() == 0));
                let n = Decimal::from_f64_exact(-x).unwrap();
                prop_assert_eq!((n.mantissa(), n.scale()), (d.mantissa(), d.scale()));
            }
            Err(e) => prop_assert!(e == Error::Overflow && (!x.is_finite() || x.abs() >= 7.9e28)),
        }
    }

    /// The text of the result read back as a double is the input (up to the 28 decimals kept): checked on values of 1e-5 to 1e15,
    /// where 28 decimals are more than enough to tell two doubles apart.
    #[test]
    fn reads_back_as_the_same_double(f in 1.0f64..10.0, k in -5i32..15) {
        let x = f * 10f64.powi(k);
        let d = Decimal::from_f64_exact(x).unwrap();
        prop_assert_eq!(d.to_string().parse::<f64>().unwrap(), x);
    }
}
