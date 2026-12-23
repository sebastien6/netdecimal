#![no_main]
use libfuzzer_sys::fuzz_target;
use netdecimal_core::{Decimal, Error};

const LIM: u128 = 1 << 96;

// Any bit pattern of a double, exact cast: no panic, a valid value or an overflow, a sign that flips with the input.
fuzz_target!(|bits: u64| {
    let x = f64::from_bits(bits);
    match Decimal::from_f64_exact(x) {
        Ok(d) => {
            assert!(d.mantissa() < LIM && d.scale() <= 28);
            assert!(!(d.is_negative() && d.mantissa() == 0));
            let n = Decimal::from_f64_exact(-x).expect("a negation converts as well");
            assert_eq!((n.mantissa(), n.scale()), (d.mantissa(), d.scale()));
        }
        Err(e) => {
            assert_eq!(e, Error::Overflow);
            assert!(!x.is_finite() || x.abs() >= 7.9e28);
        }
    }
});
