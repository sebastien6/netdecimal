//! Micro-benchmarks of the Rust core (no Python involved): `cargo bench -p netdecimal-core`.
//! Two operand sets: "typical" (up to 8 integer digits, scale 0 to 6, like business values) and "wide" (28 to 29 digits, scale up to 28,
//! which takes the slow 256-bit paths). Reference .NET 11 on the same laptop: add 9 ns, mul 14 ns, div 81 ns, round 14 ns.
use criterion::{criterion_group, criterion_main, Criterion};
use netdecimal_core::{Decimal, MidpointRounding};
use std::hint::black_box;

const LIM: u128 = 1 << 96;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}
fn operand(r: &mut Rng, wide: bool) -> Decimal {
    let (digits, scale) = if wide {
        (20 + r.next() % 9, (r.next() % 29) as u32)
    } else {
        (1 + r.next() % 8, (r.next() % 7) as u32)
    };
    let mut m: u128 = 1 + (r.next() % 9) as u128;
    for _ in 1..digits {
        m = m * 10 + (r.next() % 10) as u128;
    }
    if m >= LIM {
        m /= 10;
    }
    Decimal::from_parts(r.next().is_multiple_of(4), m, scale.min(28)).expect("in range")
}
fn set(wide: bool) -> (Vec<Decimal>, Vec<Decimal>) {
    let mut r = Rng(0x9E37_79B9_7F4A_7C15);
    (
        (0..1024).map(|_| operand(&mut r, wide)).collect(),
        (0..1024).map(|_| operand(&mut r, wide)).collect(),
    )
}

fn benches(c: &mut Criterion) {
    for (name, wide) in [("typical", false), ("wide", true)] {
        let (a, b) = set(wide);
        let texts: Vec<String> = a.iter().map(Decimal::to_string).collect();
        // the same numbers in the syntax of decimal.TryParse: spaces, groups of thousands and a trailing sign
        let dotnet_texts: Vec<String> = texts.iter().map(|t| format!(" {t}- ")).collect();
        let mut g = c.benchmark_group(name);
        macro_rules! bin {
            ($label:expr, $f:expr) => {
                g.bench_function($label, |bn| {
                    let mut i = 0usize;
                    bn.iter(|| {
                        i = (i + 1) & 1023;
                        let _ = black_box($f(black_box(&a[i]), black_box(&b[i])));
                    })
                });
            };
        }
        bin!("add", |x: &Decimal, y| x.try_add(y));
        bin!("sub", |x: &Decimal, y| x.try_sub(y));
        bin!("mul", |x: &Decimal, y| x.try_mul(y));
        bin!("div", |x: &Decimal, y| x.try_div(y));
        bin!("rem", |x: &Decimal, y| x.try_rem(y));
        bin!("cmp", |x: &Decimal, y| x.compare(y));
        bin!("min", |x: &Decimal, y| x.min(y));
        bin!("max_magnitude", |x: &Decimal, y| x.max_magnitude(y));
        bin!("is_integer", |x: &Decimal, _y| x.is_integer());
        bin!("to_i64", |x: &Decimal, _y| x.to_i64());
        bin!("to_f64", |x: &Decimal, _y| x.to_f64());
        bin!("to_bits", |x: &Decimal, _y| x.to_bits());
        bin!("from_bits", |x: &Decimal, _y| Decimal::from_bits(
            x.to_bits()
        ));
        g.bench_function("round2", |bn| {
            let mut i = 0usize;
            bn.iter(|| {
                i = (i + 1) & 1023;
                black_box(black_box(&a[i]).round(2, MidpointRounding::ToEven));
            })
        });
        g.bench_function("parse", |bn| {
            let mut i = 0usize;
            bn.iter(|| {
                i = (i + 1) & 1023;
                let _ = black_box(black_box(&texts[i]).parse::<Decimal>());
            })
        });
        g.bench_function("try_parse", |bn| {
            let mut i = 0usize;
            bn.iter(|| {
                i = (i + 1) & 1023;
                let _ = black_box(Decimal::try_parse(black_box(&dotnet_texts[i])));
            })
        });
        g.bench_function("to_string", |bn| {
            let mut i = 0usize;
            bn.iter(|| {
                i = (i + 1) & 1023;
                black_box(black_box(&a[i]).to_string());
            })
        });
        g.finish();
    }
    let doubles: Vec<f64> = (0..1024u32)
        .map(|i| f64::from(i) * 1_234.567_89 + 0.1)
        .collect();
    c.bench_function("from_f64", |bn| {
        let mut i = 0usize;
        bn.iter(|| {
            i = (i + 1) & 1023;
            let _ = black_box(Decimal::from_f64(black_box(doubles[i])));
        })
    });
    c.bench_function("from_f64_exact", |bn| {
        let mut i = 0usize;
        bn.iter(|| {
            i = (i + 1) & 1023;
            let _ = black_box(Decimal::from_f64_exact(black_box(doubles[i])));
        })
    });
}
criterion_group!(group, benches);
criterion_main!(group);
