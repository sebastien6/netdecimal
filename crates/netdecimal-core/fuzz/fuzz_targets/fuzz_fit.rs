#![no_main]
use arbitrary::Arbitrary;
use libfuzzer_sys::fuzz_target;
use netdecimal_core as nd;
use num_bigint::BigUint;

#[derive(Arbitrary, Debug)]
struct In {
    neg: bool,
    hi: u64,
    lo: u64,
    s: u8,
    sticky: bool,
}

// Differential: the u128 fast path and the arbitrary-precision path must agree on every exact value.
fuzz_target!(|i: In| {
    let u = ((i.hi as u128) << 64) | i.lo as u128;
    let s = (i.s % 64) as u32;
    assert_eq!(nd::fit_u128(i.neg, u, s, i.sticky), nd::fit_big(i.neg, &BigUint::from(u), s, i.sticky));
});
