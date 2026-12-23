#![no_main]
use arbitrary::Arbitrary;
use libfuzzer_sys::fuzz_target;
use netdecimal_core::{Decimal, Error};
use std::cmp::Ordering;

const LIM: u128 = 1 << 96;

#[derive(Arbitrary, Debug)]
struct In {
    an: bool,
    am: u128,
    asc: u8,
    bn: bool,
    bm: u128,
    bsc: u8,
    cn: bool,
    cm: u128,
    csc: u8,
}
fn mk(n: bool, m: u128, s: u8) -> Decimal {
    Decimal::from_parts(n, m % LIM, (s % 29) as u32).expect("in range")
}
// the same value and the same scale: a result must be exactly one of the operands, not a look-alike
fn same(x: &Decimal, y: &Decimal) -> bool {
    x == y
}

// Sign, predicates, min and max on any valid operands: no panic, the result is one of the operands where .NET says so, and the
// relations between the members hold.
fuzz_target!(|i: In| {
    let (a, b, c) = (mk(i.an, i.am, i.asc), mk(i.bn, i.bm, i.bsc), mk(i.cn, i.cm, i.csc));
    let zero = Decimal::ZERO;

    assert_eq!(a.sign(), match a.compare(&zero) { Ordering::Less => -1, Ordering::Equal => 0, Ordering::Greater => 1 });
    assert_eq!(a.abs().compare(&a), if a.is_negative() { Ordering::Greater } else { Ordering::Equal });
    assert!(!a.abs().is_negative());
    assert_eq!(a.is_integer(), a.trunc().compare(&a) == Ordering::Equal);
    assert_eq!(a.is_even_integer() || a.is_odd_integer(), a.is_integer());
    assert!(!(a.is_even_integer() && a.is_odd_integer()));
    assert_eq!(a.is_positive(), !a.is_negative());
    assert_eq!(a.is_canonical(), a.scale() == 0 || a.mantissa() % 10 != 0);

    // Math.Min returns b on a tie, Math.Max returns a
    let (lo, hi) = (a.min(&b), a.max(&b));
    assert!(same(&lo, &a) || same(&lo, &b));
    assert!(same(&hi, &a) || same(&hi, &b));
    assert_ne!(lo.compare(&a), Ordering::Greater);
    assert_ne!(lo.compare(&b), Ordering::Greater);
    assert_ne!(hi.compare(&a), Ordering::Less);
    assert_ne!(hi.compare(&b), Ordering::Less);
    if a.compare(&b) == Ordering::Equal {
        assert!(same(&lo, &b) && same(&hi, &a));
    }

    let (smaller, larger) = (a.min_magnitude(&b), a.max_magnitude(&b));
    assert!(same(&smaller, &a) || same(&smaller, &b));
    assert!(same(&larger, &a) || same(&larger, &b));
    assert_ne!(smaller.abs().compare(&a.abs()), Ordering::Greater);
    assert_ne!(smaller.abs().compare(&b.abs()), Ordering::Greater);
    assert_ne!(larger.abs().compare(&a.abs()), Ordering::Less);
    assert_ne!(larger.abs().compare(&b.abs()), Ordering::Less);

    match a.clamp(&b, &c) {
        Err(e) => {
            assert_eq!(e, Error::Range);
            assert_eq!(b.compare(&c), Ordering::Greater);
        }
        Ok(r) => {
            assert_ne!(b.compare(&c), Ordering::Greater);
            assert!(same(&r, &a) || same(&r, &b) || same(&r, &c));
            assert_ne!(r.compare(&b), Ordering::Less);
            assert_ne!(r.compare(&c), Ordering::Greater);
        }
    }

    let s = a.copy_sign(&b);
    assert_eq!(s.abs().compare(&a.abs()), Ordering::Equal);
    assert_eq!(s.scale(), a.scale());
    assert!(s.is_zero() || s.is_negative() == b.is_negative());
});
