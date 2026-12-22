//! `to_bits` and `from_bits` (decimal.GetBits and new decimal(int[])): the layout, the validation, and the round trip.
use netdecimal_core::{Decimal, Error};

fn d(s: &str) -> Decimal {
    s.parse().expect("a decimal")
}

#[test]
fn layout_matches_get_bits() {
    assert_eq!(d("1.50").to_bits(), [150, 0, 0, 2 << 16]);
    assert_eq!(d("-1.50").to_bits(), [150, 0, 0, i32::MIN | 2 << 16]);
    assert_eq!(Decimal::MAX.to_bits(), [-1, -1, -1, 0]);
    assert_eq!(Decimal::MIN.to_bits(), [-1, -1, -1, i32::MIN]);
    assert_eq!(
        d("0.0000000000000000000000000001").to_bits(),
        [1, 0, 0, 28 << 16]
    );
    assert_eq!(d("18446744073709551616").to_bits(), [0, 0, 1, 0]);
}

#[test]
fn from_bits_keeps_the_scale() {
    assert_eq!(
        Decimal::from_bits([150, 0, 0, 2 << 16])
            .unwrap()
            .to_string(),
        "1.50"
    );
    assert_eq!(
        Decimal::from_bits([150, 0, 0, i32::MIN | 2 << 16])
            .unwrap()
            .to_string(),
        "-1.50"
    );
    // a negative zero loses its sign: the type has none
    let z = Decimal::from_bits([0, 0, 0, i32::MIN | 3 << 16]).unwrap();
    assert_eq!(z.to_string(), "0.000");
    assert!(!z.is_negative());
}

#[test]
fn from_bits_rejects_what_net_rejects() {
    for flags in [
        1,
        0xFFFF,
        1 << 24,
        1 << 30,
        29 << 16,
        255 << 16,
        0x7FFF_FFFF,
        (1 << 24) | (2 << 16),
    ] {
        assert_eq!(
            Decimal::from_bits([5, 0, 0, flags]),
            Err(Error::Bits),
            "flags {flags:#x}"
        );
    }
    assert_eq!(Error::Bits.to_string(), "Value was invalid.");
}

#[test]
fn round_trip() {
    for s in [
        "0",
        "1.0",
        "-3.140",
        "79228162514264337593543950335",
        "-0.5000000000000000000000000000",
        "0.00",
    ] {
        let x = d(s);
        assert_eq!(
            Decimal::from_bits(x.to_bits()).unwrap().to_string(),
            x.to_string(),
            "{s}"
        );
    }
}
