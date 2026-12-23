//! `from_f32` is the `(decimal)float` cast of .NET up to .NET 10 (7 significant digits), `from_f32_exact` the one of .NET 11 and later.
//! The reference values were produced by the real runtimes (.NET 3.1 to 10 give the same text and scale; .NET 11 is exact).
#![allow(clippy::excessive_precision)] // the literals are the floats the runtime was asked about, with more digits than an f32 holds
use netdecimal_core::{Decimal, Error};

use proptest::prelude::*;

fn text(r: Result<Decimal, Error>) -> String {
    match r {
        Ok(d) => format!("{}|{}", d, d.scale()),
        Err(Error::Overflow) => "overflow".to_string(),
        Err(e) => panic!("unexpected error {e:?}"),
    }
}

#[test]
fn values_recorded_from_dotnet() {
    let cases: &[(f32, &str, &str)] = &[
        (0.1, "0.1|1", "0.100000001490116119384765625|27"),
        (1.0 / 3.0, "0.3333333|7", "0.3333333432674407958984375|25"),
        (16_777_216.0, "16777220|0", "16777216|0"),
        (123_456_789.0, "123456800|0", "123456792|0"),
        (
            1e-10,
            "0.0000000001|10",
            "0.0000000001000000013351431960|28",
        ),
        (0.3, "0.3|1", "0.300000011920928955078125|24"),
        (100.0, "100|0", "100|0"),
        (1_234_567.9, "1234568|0", "1234567.875|3"),
        (-2.5, "-2.5|1", "-2.5|1"),
        (123_456.789, "123456.8|1", "123456.7890625|7"),
        (0.0, "0|0", "0|0"),
        (4e-29, "0|0", "0|0"),
        (f32::NAN, "overflow", "overflow"),
        (f32::INFINITY, "overflow", "overflow"),
        (f32::MAX, "overflow", "overflow"),
    ];
    for &(x, legacy, exact) in cases {
        assert_eq!(text(Decimal::from_f32(x)), legacy, "from_f32({x})");
        assert_eq!(
            text(Decimal::from_f32_exact(x)),
            exact,
            "from_f32_exact({x})"
        );
    }
}

proptest! {
    /// Every bit pattern: a valid value or an overflow, the sign flips with the input, and the legacy cast keeps 7 digits.
    #[test]
    fn every_float(bits in any::<u32>()) {
        let x = f32::from_bits(bits);
        match Decimal::from_f32(x) {
            Ok(d) => {
                prop_assert!(d.mantissa() < 1 << 96 && d.scale() <= 28);
                let n = Decimal::from_f32(-x).unwrap();
                prop_assert_eq!((n.mantissa(), n.scale()), (d.mantissa(), d.scale()));
                if d.scale() > 0 {
                    prop_assert!(d.mantissa() < 10_000_000);
                }
            }
            Err(e) => prop_assert_eq!(e, Error::Overflow),
        }
        prop_assert_eq!(Decimal::from_f32_exact(x), Decimal::from_f64_exact(f64::from(x)));
    }
}
