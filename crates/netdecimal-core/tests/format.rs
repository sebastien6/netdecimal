//! `Decimal::format` (decimal.ToString(format, provider)): the standard formats, custom formats, cultures, the version switches and the errors.
use netdecimal_core::{Decimal, Error, NumberFormat};

fn f(value: &str, format: &str, culture: &str) -> String {
    let d: Decimal = value.parse().unwrap();
    d.format(format, NumberFormat::culture(culture).unwrap(), 9)
        .unwrap()
}

#[test]
fn standard_formats() {
    assert_eq!(f("1234.5678", "N2", "en-US"), "1,234.57");
    assert_eq!(f("1234.5678", "N2", "de-DE"), "1.234,57");
    assert_eq!(f("1234.5678", "N2", "fr-FR"), "1\u{202f}234,57");
    assert_eq!(f("1234.5", "C", "en-US"), "$1,234.50");
    assert_eq!(f("-1234.5", "C", "de-DE"), "-1.234,50 \u{20ac}");
    assert_eq!(f("1234.5", "C", "ja-JP"), "\u{ffe5}1,235");
    assert_eq!(f("0.256", "P1", ""), "25.6 %");
    assert_eq!(f("0.256", "P1", "en-US"), "25.6%");
    assert_eq!(f("1234.5678", "F1", ""), "1234.6");
    assert_eq!(f("1234.5678", "E3", ""), "1.235E+003");
    assert_eq!(f("1.50", "G", ""), "1.50");
    assert_eq!(f("1.50", "", ""), "1.50");
    assert_eq!(f("-0.001", "F2", ""), "0.00");
}

#[test]
fn custom_formats() {
    assert_eq!(f("1234.5678", "#,##0.00", ""), "1,234.57");
    assert_eq!(f("0.5", "0.0%", ""), "50.0%");
    assert_eq!(f("1234.5678", "0.###E+00", ""), "1.235E+03");
    assert_eq!(f("-5", "0;(0)", ""), "(5)");
    assert_eq!(f("0", "0;(0);zero", ""), "zero");
    assert_eq!(f("1234", "'#'0", ""), "#1234");
    assert_eq!(f("2.5", "0", ""), "3");
}

#[test]
fn errors_and_versions() {
    let one: Decimal = "1.5".parse().unwrap();
    let inv = &NumberFormat::INVARIANT;
    assert_eq!(one.format("D", inv, 9), Err(Error::Format));
    assert_eq!(one.format("X8", inv, 9), Err(Error::Format));
    assert_eq!(one.format("F2000000", inv, 9), Err(Error::Range));
    assert_eq!(one.format("F999999999999", inv, 9), Err(Error::Format));
    assert_eq!(one.format("R", inv, 9).as_deref(), Ok("1.5"));
    assert_eq!(one.format("R", inv, 6), Err(Error::Format));
    assert_eq!(one.format("F100", inv, 5).as_deref(), Ok("F102"));
    assert_eq!(one.format("F100", inv, 6).unwrap().len(), 102);
}

#[test]
fn a_value_that_rounds_up_through_the_nines() {
    assert_eq!(f("9.995", "F2", ""), "10.00");
    assert_eq!(
        f("99999999999999999999999999.99", "N0", ""),
        "100,000,000,000,000,000,000,000,000"
    );
    assert_eq!(
        f("0.0000000000000000000000000015", "F27", ""),
        "0.000000000000000000000000002"
    );
}
