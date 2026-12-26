#![no_main]
use arbitrary::Arbitrary;
use libfuzzer_sys::fuzz_target;
use netdecimal_core::{Decimal, Error, MidpointRounding};

const LIM: u128 = 1 << 96;

#[derive(Arbitrary, Debug)]
struct In {
    an: bool,
    am: u128,
    asc: u8,
    bn: bool,
    bm: u128,
    bsc: u8,
    dp: u8,
    away: bool,
}
fn mk(n: bool, m: u128, s: u8) -> Decimal {
    let m = m % LIM;
    Decimal::from_parts(n, m, (s % 29) as u32).expect("in range")
}
fn valid(d: &Decimal) -> bool {
    d.mantissa() < LIM && d.scale() <= 28 && !(d.is_negative() && d.mantissa() == 0)
}

// Every operation on any valid operands: no panic (debug build: overflow checks on), a valid result or a documented error,
// and the algebraic identities that must hold.
fuzz_target!(|i: In| {
    let (a, b) = (mk(i.an, i.am, i.asc), mk(i.bn, i.bm, i.bsc));
    for r in [a.try_add(&b), a.try_sub(&b), a.try_mul(&b), a.try_div(&b), a.try_rem(&b)] {
        match r {
            Ok(d) => assert!(valid(&d), "{d:?}"),
            Err(Error::Overflow) | Err(Error::DivideByZero) => {}
            Err(e) => panic!("unexpected {e:?} from arithmetic"),
        }
    }
    assert_eq!(a.try_add(&b), b.try_add(&a));
    assert_eq!(a.try_mul(&b), b.try_mul(&a));
    assert_eq!(a.compare(&b), b.compare(&a).reverse());
    let dp = (i.dp % 29) as u32;
    for mode in [MidpointRounding::ToEven, MidpointRounding::AwayFromZero, MidpointRounding::ToZero] {
        assert!(valid(&a.round(dp, mode)));
    }
    // the directed modes bracket the value, and the nearest modes stay between them
    let (low, high) = (a.round(dp, MidpointRounding::ToNegativeInfinity), a.round(dp, MidpointRounding::ToPositiveInfinity));
    assert!(valid(&low) && valid(&high));
    assert!(low.compare(&a).is_le() && a.compare(&high).is_le());
    let near = a.round(dp, if i.away { MidpointRounding::AwayFromZero } else { MidpointRounding::ToEven });
    assert!(low.compare(&near).is_le() && near.compare(&high).is_le());
    for r in [a.trunc(), a.floor(), a.ceil()] {
        assert!(valid(&r));
    }
    assert_eq!(a.to_string().parse::<Decimal>(), Ok(a));
});
