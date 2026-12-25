//! `Decimal::try_parse` (decimal.TryParse, `NumberStyles.Number`, invariant culture): what it accepts, what it refuses, how it differs from `FromStr`.
use netdecimal_core::Decimal;

fn p(s: &str) -> Option<String> {
    Decimal::try_parse(s).map(|d| d.to_string())
}

#[test]
fn accepts_the_number_style() {
    assert_eq!(p("1.5").as_deref(), Some("1.5"));
    assert_eq!(p(" \t1.5\r\n").as_deref(), Some("1.5"));
    assert_eq!(p("+1.5").as_deref(), Some("1.5"));
    assert_eq!(p("1.5-").as_deref(), Some("-1.5"));
    assert_eq!(p("1 -").as_deref(), Some("-1"));
    assert_eq!(p("1,000.5").as_deref(), Some("1000.5"));
    assert_eq!(p("1,,0").as_deref(), Some("10"));
    assert_eq!(p(".5").as_deref(), Some("0.5"));
    assert_eq!(p("5.").as_deref(), Some("5"));
    assert_eq!(p("1.50").as_deref(), Some("1.50"));
    assert_eq!(p("1\0\0").as_deref(), Some("1"));
}

#[test]
fn refuses_what_decimal_try_parse_refuses() {
    for text in [
        "", " ", ".", ",", ",1", "-", "1e3", "$1", "(1.5)", "1 5", "- 1", "-1-", "+-1", "1.2.3",
        "1.5,5", "\u{a0}1", "٣", "\0 1",
    ] {
        assert_eq!(p(text), None, "{text:?}");
    }
}

#[test]
fn refuses_a_value_that_does_not_fit() {
    assert!(p("79228162514264337593543950335").is_some());
    assert_eq!(p("79228162514264337593543950336"), None);
    assert_eq!(p("-79228162514264337593543950336"), None);
}

#[test]
fn rounds_beyond_28_decimals_half_to_even() {
    assert_eq!(
        p("0.00000000000000000000000000005").as_deref(),
        Some("0.0000000000000000000000000000")
    );
    assert_eq!(
        p("0.00000000000000000000000000015").as_deref(),
        Some("0.0000000000000000000000000002")
    );
}

#[test]
fn from_str_is_unchanged_and_reads_an_exponent() {
    assert_eq!("1.5e3".parse::<Decimal>().unwrap().to_string(), "1500");
    assert_eq!(p("1.5e3"), None);
}

#[test]
fn a_zero_has_no_sign() {
    assert_eq!(p("-0").as_deref(), Some("0"));
    assert_eq!(p("0.00-").as_deref(), Some("0.00"));
}

mod styles {
    use netdecimal_core::{Decimal, Error, NumberFormat, NumberStyles};

    fn q(s: &str, styles: NumberStyles, culture: &str, dotnet: u32) -> Option<String> {
        let f = NumberFormat::culture(culture).expect("culture");
        Decimal::try_parse_styles(s, styles, f, dotnet)
            .unwrap()
            .map(|d| d.to_string())
    }

    #[test]
    fn composite_styles() {
        let f = &NumberFormat::INVARIANT;
        assert_eq!(
            Decimal::parse_styles("1e3", NumberStyles(0xA7), f, 9)
                .unwrap()
                .to_string(),
            "1000"
        );
        assert_eq!(
            Decimal::parse_styles("(1.5)", NumberStyles(0x7F), f, 9)
                .unwrap()
                .to_string(),
            "-1.5"
        );
        assert_eq!(q(" 1", NumberStyles(0), "", 9), None);
    }

    #[test]
    fn cultures() {
        assert_eq!(
            q("$1,234.50", NumberStyles(0x17F), "en-US", 9).as_deref(),
            Some("1234.50")
        );
        assert_eq!(
            q("1.234,5 €", NumberStyles(0x17F), "de-DE", 9).as_deref(),
            Some("1234.5")
        );
        assert_eq!(
            q("1\u{202f}234,5", NumberStyles(0x6F), "fr-FR", 9).as_deref(),
            Some("1234.5")
        );
        assert_eq!(q("1,2,3", NumberStyles(0x6F), "de-DE", 9), None);
    }

    #[test]
    fn dotnet_11_treats_the_spaces_alike() {
        assert_eq!(q("1\u{a0}234,5", NumberStyles(0x6F), "fr-FR", 9), None);
        assert_eq!(
            q("1\u{a0}234,5", NumberStyles(0x6F), "fr-FR", 11).as_deref(),
            Some("1234.5")
        );
    }

    #[test]
    fn errors() {
        let f = &NumberFormat::INVARIANT;
        assert!(matches!(
            Decimal::parse_styles("1", NumberStyles(0x200), f, 9),
            Err(Error::Range)
        ));
        assert!(matches!(
            Decimal::try_parse_styles("1", NumberStyles(0x400), f, 9),
            Err(Error::Range)
        ));
        assert!(matches!(
            Decimal::parse_styles("x", NumberStyles(0x6F), f, 9),
            Err(Error::Format)
        ));
        assert!(matches!(
            Decimal::parse_styles("79228162514264337593543950336", NumberStyles(0x6F), f, 9),
            Err(Error::Overflow)
        ));
        assert!(NumberFormat::culture("xx-YY").is_none());
        assert!(NumberFormat::culture("DE-de").is_some());
    }
}
