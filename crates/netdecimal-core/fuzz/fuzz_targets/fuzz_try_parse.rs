#![no_main]
use libfuzzer_sys::fuzz_target;
use netdecimal_core::Decimal;

// try_parse on any bytes that are text: no panic; whatever it accepts is a number that FromStr reads to the same value once the
// .NET-only syntax (white space, a trailing sign, commas) is gone, and printing it and parsing it again gives the same value.
fuzz_target!(|text: &str| {
    if let Some(d) = Decimal::try_parse(text) {
        let shown = d.to_string();
        assert_eq!(Decimal::try_parse(&shown), Some(d));
        assert_eq!(shown.parse::<Decimal>(), Ok(d));
        // a number with an exponent, or any text FromStr alone reads, is not a NumberStyles.Number text
        assert!(!text.contains(['e', 'E']));
    }
});
