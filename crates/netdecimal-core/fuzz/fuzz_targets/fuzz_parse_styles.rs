#![no_main]
use libfuzzer_sys::fuzz_target;
use netdecimal_core::{Decimal, Error, NumberFormat, NumberStyles, CULTURES};

// parse_styles on any text, any styles bits, any culture and both .NET behaviours: no panic; the answer is a decimal, Format or
// Overflow (Range only for styles a decimal refuses); try_parse_styles agrees; what it accepts prints and parses again to itself.
fuzz_target!(|input: (&str, u32, u8, bool)| {
    let (text, bits, culture, modern) = input;
    let format: &NumberFormat = &CULTURES[usize::from(culture) % CULTURES.len()];
    let styles = NumberStyles(bits);
    let dotnet = if modern { 11 } else { 9 };
    match (Decimal::parse_styles(text, styles, format, dotnet), Decimal::try_parse_styles(text, styles, format, dotnet)) {
        (Ok(d), Ok(Some(t))) => {
            assert_eq!(d, t);
            assert_eq!(d.to_string().parse::<Decimal>(), Ok(d));
        }
        (Err(Error::Range), Err(Error::Range)) => assert!(!styles.is_valid()),
        (Err(Error::Format | Error::Overflow), Ok(None)) => {}
        other => panic!("parse and try_parse disagree: {other:?}"),
    }
});
