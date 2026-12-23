//! Sign, predicates, min and max. The recorded answers of the real runtime are replayed by the Python and Node suites
//! (`testdata/dotnet/member_vectors.txt.gz`); these are the cases that need no file.
use netdecimal_core::{Decimal, Error};

fn d(text: &str) -> Decimal {
    text.parse().expect("a decimal")
}

#[test]
fn constants_and_sign() {
    assert_eq!(Decimal::ONE.to_string(), "1");
    assert_eq!(Decimal::MINUS_ONE.to_string(), "-1");
    assert_eq!(
        (d("5").sign(), d("-0.5").sign(), d("0.00").sign()),
        (1, -1, 0)
    );
}

#[test]
fn a_tie_picks_the_operand_dotnet_picks() {
    assert_eq!(d("1.0").min(&d("1.00")).to_string(), "1.00");
    assert_eq!(d("1.0").max(&d("1.00")).to_string(), "1.0");
    assert_eq!(d("1.0").max_magnitude(&d("-1.00")).to_string(), "1.0");
    assert_eq!(d("-1.0").max_magnitude(&d("1.00")).to_string(), "1.00");
    assert_eq!(d("1.0").min_magnitude(&d("-1.00")).to_string(), "-1.00");
    assert_eq!(d("-1.0").min_magnitude(&d("1.00")).to_string(), "-1.0");
}

#[test]
fn clamp_limits_and_refuses_an_inverted_range() {
    assert_eq!(
        d("5.00").clamp(&d("3.0"), &d("3.00")).unwrap().to_string(),
        "3.00"
    );
    assert_eq!(
        d("0.50").clamp(&d("0"), &d("1")).unwrap().to_string(),
        "0.50"
    );
    assert_eq!(d("1").clamp(&d("3"), &d("1")), Err(Error::Range));
}

#[test]
fn predicates() {
    assert!(d("1.00").is_integer() && !d("1.5").is_integer());
    assert!(d("0").is_even_integer() && d("-3.00").is_odd_integer());
    assert!(!d("1.5").is_even_integer() && !d("1.5").is_odd_integer());
    assert!(Decimal::MAX.is_odd_integer());
    assert!(d("10").is_canonical() && d("1.5").is_canonical());
    assert!(!d("1.0").is_canonical() && !d("0.00").is_canonical());
    assert!(Decimal::ZERO.is_positive() && !Decimal::ZERO.is_negative());
}

#[test]
fn copy_sign_and_abs() {
    assert_eq!(d("5.0").copy_sign(&d("-1")).to_string(), "-5.0");
    assert_eq!(d("-5").copy_sign(&d("1")).to_string(), "5");
    assert_eq!(d("0").copy_sign(&d("-1")).to_string(), "0");
    assert_eq!(Decimal::MIN.abs(), Decimal::MAX);
}
