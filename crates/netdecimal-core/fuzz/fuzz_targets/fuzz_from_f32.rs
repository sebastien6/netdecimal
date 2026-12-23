#![no_main]
use libfuzzer_sys::fuzz_target;
use netdecimal_core::{Decimal, Error};

const LIM: u128 = 1 << 96;

// Any bit pattern of a float, both casts: no panic, a valid value or an overflow, a sign that flips with the input, and a result that depends
// on nothing but the bits. The 7-digit cast never has more than 7 significant digits; the exact cast is the exact cast of the widened double.
fuzz_target!(|bits: u32| {
    let x = f32::from_bits(bits);
    match Decimal::from_f32(x) {
        Ok(d) => {
            assert!(d.mantissa() < LIM && d.scale() <= 28);
            assert!(!(d.is_negative() && d.mantissa() == 0));
            assert_eq!(Decimal::from_f32(x), Ok(d));
            let n = Decimal::from_f32(-x).expect("a negation converts as well");
            assert_eq!((n.mantissa(), n.scale()), (d.mantissa(), d.scale()));
            if d.scale() > 0 {
                assert!(d.mantissa() < 10_000_000, "{x} {d}");
            }
        }
        Err(e) => {
            assert_eq!(e, Error::Overflow);
            assert!(!x.is_finite() || x.abs() >= 2f32.powi(95));
        }
    }
    assert_eq!(Decimal::from_f32_exact(x), Decimal::from_f64_exact(f64::from(x)));
});
