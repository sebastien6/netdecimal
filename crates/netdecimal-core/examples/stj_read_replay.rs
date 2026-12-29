//! Replays every case of a run of the System.Text.Json reader oracle (netdecimal-bench, `make stj-reader`) through the core reader and counts the
//! differences by category, for one runtime of the run.
//!
//!     cargo run --release -p netdecimal-core --features json --example stj_read_replay -- RUN_DIR [VERSION] [floats]
//!
//! With `floats` the numbers with a fraction or an exponent are read as `f64` and compared with `TryGetDouble` (identical from .NET 7; .NET Core 3.1 to 6 are one unit
//! in the last place off for some 16 to 17 digit numbers, which shows as a few wrong).
//!
//! RUN_DIR holds `cases.jsonl` and `out_<VERSION>.txt` (default 8.0.34). Only the option sets `default` and `doc` are compared (the others read
//! comments or trailing commas, which the core reader refuses). A case is wrong when the core reader accepts what .NET refuses, refuses what .NET
//! accepts and could convert, reads another event, or another decimal value. Not compared: a string or name .NET reads but cannot convert to a string
//! (a lone surrogate), a number .NET cannot convert to a `decimal` (the core reader gives an exact integer of any size or refuses it).
use serde_json::Value;
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};

#[path = "../tests/common/stj_read.rs"]
mod stj_read;
#[path = "../tests/common/stj_tree.rs"]
mod stj_tree;
use stj_read::{check, Verdict};
use stj_tree::base64_decode;

#[derive(Default)]
struct Count {
    cases: u64,
    skipped: u64,
    not_convertible: u64,
    wrong: u64,
    first: Vec<String>,
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = args.get(1).expect("RUN_DIR");
    let version = args.get(2).map_or("8.0.34", String::as_str);
    let floats = args.iter().any(|a| a == "floats");
    let cases = std::fs::File::open(format!("{dir}/cases.jsonl")).expect("cases.jsonl");
    let outs = std::fs::File::open(format!("{dir}/out_{version}.txt")).expect("out file");
    let mut outs = BufReader::new(outs).lines();
    let mut by_category: BTreeMap<String, Count> = BTreeMap::new();
    for line in BufReader::with_capacity(1 << 20, cases).lines() {
        let line = line.unwrap();
        let want = outs.next().expect("fewer answers than cases").unwrap();
        let case: Value = serde_json::from_str(&line).unwrap();
        let (set, input, category) = (
            case[0].as_str().unwrap(),
            base64_decode(case[1].as_str().unwrap()),
            case[2].as_str().unwrap(),
        );
        let count = by_category.entry(category.to_string()).or_default();
        count.cases += 1;
        if !matches!(set, "default" | "doc") || want.starts_with("BUILD") {
            count.skipped += 1;
            continue;
        }
        match check(&input, &want, floats) {
            Verdict::Same => {}
            Verdict::Refused => count.not_convertible += 1,
            Verdict::Wrong { theirs, ours } => {
                count.wrong += 1;
                if count.first.len() < 3 {
                    count.first.push(format!(
                        "{set} {:?}\n    .NET {}\n    core {}",
                        String::from_utf8_lossy(&input)
                            .chars()
                            .take(80)
                            .collect::<String>(),
                        theirs.chars().take(110).collect::<String>(),
                        ours.chars().take(110).collect::<String>()
                    ));
                }
            }
        }
    }
    assert!(outs.next().is_none(), "more answers than cases");
    let (mut cases, mut skipped, mut conv, mut wrong) = (0, 0, 0, 0);
    println!(
        "{:28}{:>12}{:>12}{:>14}{:>10}",
        "category", "cases", "skipped", "unconvertible", "wrong"
    );
    for (category, c) in &by_category {
        println!(
            "{category:28}{:>12}{:>12}{:>14}{:>10}",
            c.cases, c.skipped, c.not_convertible, c.wrong
        );
        for f in &c.first {
            println!("  {f}");
        }
        cases += c.cases;
        skipped += c.skipped;
        conv += c.not_convertible;
        wrong += c.wrong;
    }
    println!(
        "\n{cases} cases, {skipped} skipped, {} compared ({conv} refused because .NET could not convert a string or number), {wrong} wrong (.NET {version})",
        cases - skipped
    );
    std::process::exit(i32::from(wrong != 0));
}
