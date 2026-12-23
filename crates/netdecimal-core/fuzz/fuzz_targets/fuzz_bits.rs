#![no_main]
use libfuzzer_sys::fuzz_target;
use netdecimal_core::{Decimal, Error};

// to_bits and from_bits on any four integers: no panic, valid exactly when .NET says so (the flags hold only the scale, 0 to 28, in bits 16 to 23
// and the sign in bit 31), and the bits of a result give the same value back.
fuzz_target!(|words: [i32; 4]| {
    let flags = words[3] as u32;
    let valid = flags & 0x7F00_FFFF == 0 && (flags >> 16) & 0xFF <= 28;
    match Decimal::from_bits(words) {
        Err(e) => {
            assert!(!valid);
            assert_eq!(e, Error::Bits);
        }
        Ok(d) => {
            assert!(valid);
            let back = d.to_bits();
            // the value and the scale come back as given; a negative zero loses its sign
            let zero = words[0] == 0 && words[1] == 0 && words[2] == 0;
            let expect = if zero { [0, 0, 0, words[3] & i32::MAX] } else { words };
            assert_eq!(back, expect);
            assert_eq!(Decimal::from_bits(back), Ok(d));
        }
    }
});
