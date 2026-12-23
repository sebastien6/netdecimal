//! Conversions out of a decimal: truncating integer casts and `ToDouble` / `ToSingle`. The recorded answers of the real runtime are
//! replayed by the Python and Node test suites (`testdata/dotnet/convert_vectors.txt.gz`); these are the cases that need no file.
use netdecimal_core::{Decimal, Error};

fn d(text: &str) -> Decimal {
    text.parse().expect("a decimal")
}

#[test]
fn integers_truncate_towards_zero() {
    assert_eq!(d("2.9").to_i32(), Ok(2));
    assert_eq!(d("-2.9").to_i32(), Ok(-2));
    assert_eq!(d("-0.9").to_u8(), Ok(0)); // an unsigned type accepts a negative fraction: it truncates to 0
    assert_eq!(d("255.99").to_u8(), Ok(255));
    assert_eq!(d("-128.5").to_i8(), Ok(-128));
}

#[test]
fn integers_overflow_outside_their_range() {
    assert_eq!(d("256").to_u8(), Err(Error::Overflow));
    assert_eq!(d("-1").to_u8(), Err(Error::Overflow));
    assert_eq!(d("128").to_i8(), Err(Error::Overflow));
    assert_eq!(d("2147483648").to_i32(), Err(Error::Overflow));
    assert_eq!(d("-2147483649").to_i32(), Err(Error::Overflow));
    assert_eq!(d("18446744073709551616").to_u64(), Err(Error::Overflow));
    assert_eq!(Decimal::MAX.to_i64(), Err(Error::Overflow));
    assert_eq!(Decimal::MIN.to_i64(), Err(Error::Overflow));
}

#[test]
fn the_limits_themselves_convert() {
    assert_eq!(d("9223372036854775807").to_i64(), Ok(i64::MAX));
    assert_eq!(d("-9223372036854775808").to_i64(), Ok(i64::MIN));
    assert_eq!(d("18446744073709551615").to_u64(), Ok(u64::MAX));
    assert_eq!(Decimal::MAX.trunc_i128(), (1i128 << 96) - 1);
    assert_eq!(Decimal::MIN.trunc_i128(), -((1i128 << 96) - 1));
}

#[test]
fn doubles() {
    assert_eq!(d("1.5").to_f64(), 1.5);
    assert_eq!(d("-1.5").to_f64(), -1.5);
    assert_eq!(d("0.1").to_f64(), 0.1);
    assert_eq!(d("0").to_f64(), 0.0);
    assert_eq!(Decimal::MAX.to_f64(), 7.922_816_251_426_434e28);
}

#[test]
fn single_is_the_double_narrowed() {
    assert_eq!(d("0.1").to_f32(), 0.1_f32);
    assert_eq!(Decimal::MAX.to_f32(), Decimal::MAX.to_f64() as f32);
}
