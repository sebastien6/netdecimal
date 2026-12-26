#![no_main]
use libfuzzer_sys::fuzz_target;
use netdecimal_core::{Decimal, Error, CULTURES};

// format on any decimal, any text as the format, any culture of the table and any .NET version: no panic; the only errors are Format and
// Range (a precision above 1,000,000); "G" is the text of the value (with the decimal separator of the culture) and the empty format is "G".
fuzz_target!(|input: (u128, u32, bool, &str, u8, u8)| {
    let (m, s, neg, format, culture, version) = input;
    let Some(d) = Decimal::from_parts(neg, m, s % 29).ok() else { return };
    let cf = &CULTURES[usize::from(culture) % CULTURES.len()];
    let dotnet = [3, 5, 6, 7, 9, 11][usize::from(version) % 6];
    match d.format(format, cf, dotnet) {
        Ok(_) | Err(Error::Format | Error::Range) => {}
        Err(e) => panic!("unexpected error {e:?}"),
    }
    assert_eq!(d.format("G", cf, dotnet).ok().map(|t| t.replace(cf.number_decimal, ".")), Some(d.to_string()));
    assert_eq!(d.format("", cf, dotnet), d.format("G", cf, dotnet));
});
