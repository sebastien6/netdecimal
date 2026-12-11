//! The core is made of pure functions over `Copy` values and an immutable table: there is no lock, atomic or shared mutable state, so
//! a data race or a deadlock cannot exist. This test states it: the type is Send + Sync, and many threads computing the same
//! operations get the same results as one thread (it also runs under Miri, which reports data races).
use netdecimal_core::Decimal;

const LIM: u128 = 1 << 96;
use std::sync::Arc;

fn assert_send_sync<T: Send + Sync + 'static>() {}

fn work(a: &[Decimal], b: &[Decimal]) -> Vec<String> {
    let mut out = Vec::new();
    for (x, y) in a.iter().zip(b) {
        for r in [
            x.try_add(y),
            x.try_sub(y),
            x.try_mul(y),
            x.try_div(y),
            x.try_rem(y),
        ] {
            out.push(match r {
                Ok(d) => d.to_string(),
                Err(e) => format!("{e:?}"),
            });
        }
    }
    out
}

#[test]
fn types_are_send_and_sync() {
    assert_send_sync::<Decimal>();
    assert_send_sync::<Vec<Decimal>>();
}

#[test]
fn concurrent_results_equal_sequential_results() {
    let n = if cfg!(miri) { 20 } else { 2000 };
    let mk = |seed: u128| -> Vec<Decimal> {
        (0..n as u128)
            .map(|i| {
                let m = (i * 7919 + seed * 104729) % LIM + 1;
                Decimal::from_parts((i + seed).is_multiple_of(3), m, ((i + seed) % 29) as u32)
                    .unwrap()
            })
            .collect()
    };
    let (a, b) = (Arc::new(mk(1)), Arc::new(mk(2)));
    let expected = work(&a, &b);
    let handles: Vec<_> = (0..8)
        .map(|_| {
            let (a, b) = (a.clone(), b.clone());
            std::thread::spawn(move || work(&a, &b))
        })
        .collect();
    for h in handles {
        assert_eq!(h.join().expect("thread panicked"), expected);
    }
}
