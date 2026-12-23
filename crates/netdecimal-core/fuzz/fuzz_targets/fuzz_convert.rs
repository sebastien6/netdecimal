#![no_main]
use arbitrary::Arbitrary;
use libfuzzer_sys::fuzz_target;
use netdecimal_core::{Decimal, Error};
use std::cmp::Ordering;

const LIM: u128 = 1 << 96;

#[derive(Arbitrary, Debug)]
struct In {
    an: bool,
    am: u128,
    asc: u8,
    bn: bool,
    bm: u128,
    bsc: u8,
}
fn mk(n: bool, m: u128, s: u8) -> Decimal {
    Decimal::from_parts(n, m % LIM, (s % 29) as u32).expect("in range")
}
fn check<T: Into<i128>>(r: Result<T, Error>, truncated: i128, lo: i128, hi: i128) {
    match r {
        Ok(v) => assert_eq!(v.into(), truncated),
        Err(e) => {
            assert_eq!(e, Error::Overflow);
            assert!(truncated < lo || truncated > hi, "{truncated} fits");
        }
    }
}

// Every conversion out of a decimal: no panic; an integer cast is the truncated value or Overflow exactly when it does not fit;
// the double is finite, has the sign of the value, is monotonic when exact and stays within two ulps of the nearest double.
fuzz_target!(|i: In| {
    let (a, b) = (mk(i.an, i.am, i.asc), mk(i.bn, i.bm, i.bsc));
    let t = a.trunc_i128();
    assert_eq!(Decimal::from(0).compare(&a.trunc()), if t > 0 { Ordering::Less } else if t < 0 { Ordering::Greater } else { Ordering::Equal });
    check(a.to_u8(), t, 0, i128::from(u8::MAX));
    check(a.to_i8(), t, i128::from(i8::MIN), i128::from(i8::MAX));
    check(a.to_u16(), t, 0, i128::from(u16::MAX));
    check(a.to_i16(), t, i128::from(i16::MIN), i128::from(i16::MAX));
    check(a.to_u32(), t, 0, i128::from(u32::MAX));
    check(a.to_i32(), t, i128::from(i32::MIN), i128::from(i32::MAX));
    check(a.to_u64(), t, 0, i128::from(u64::MAX));
    check(a.to_i64(), t, i128::from(i64::MIN), i128::from(i64::MAX));

    let (legacy, exact) = (a.to_f64(), a.to_f64_exact());
    assert!(legacy.is_finite() && exact.is_finite());
    if a.is_zero() {
        assert!(legacy == 0.0 && exact == 0.0);
    } else {
        assert_eq!(legacy.is_sign_negative(), a.is_negative());
        assert_eq!(exact.is_sign_negative(), a.is_negative());
        // the legacy formula rounds up to twice: never more than two ulps from the nearest double
        let ulp = f64::EPSILON * exact.abs();
        assert!((legacy - exact).abs() <= 2.0 * ulp, "{a} {legacy} {exact}");
    }
    if a.compare(&b) != Ordering::Greater {
        assert!(a.to_f64_exact() <= b.to_f64_exact());
    }
    assert_eq!(a.to_f32(), legacy as f32);
    // one rounding straight to f32: never farther from the value than the double narrowed to f32 (two roundings)
    let single = a.to_f32_exact();
    assert!(single.is_finite());
    assert!((f64::from(single) - exact).abs() <= (f64::from(exact as f32) - exact).abs());
});
