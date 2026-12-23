#![no_main]
use libfuzzer_sys::fuzz_target;
use netdecimal_core::Decimal;

const LIM: u128 = 1 << 96;

// Any text: no panic. A value that parses must print and parse back to the same value.
fuzz_target!(|data: &[u8]| {
    if let Ok(text) = std::str::from_utf8(data) {
        if let Ok(d) = text.parse::<Decimal>() {
            assert!(d.mantissa() < LIM && d.scale() <= 28 && !(d.is_negative() && d.mantissa() == 0));
            assert_eq!(d.to_string().parse::<Decimal>(), Ok(d));
        }
    }
});
