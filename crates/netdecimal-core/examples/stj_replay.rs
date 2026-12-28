//! Replays every case of a run of the System.Text.Json writer oracle (netdecimal-bench, `make stj-writer`) through the STJ style of the core writer and counts the
//! differences by category, for one runtime of the run.
//!
//!     cargo run --release -p netdecimal-core --features json --example stj_replay -- RUN_DIR [VERSION] [core3]
//!
//! RUN_DIR holds `cases.jsonl` and `out_<VERSION>.txt` (default 8.0.34). Only the option sets `default` and `string` are imitated; the others are counted as skipped, and so
//! are the cases the oracle cannot express (an integer beyond `long`, which `System.Text.Json` writes as an object of its properties) and, with `core3`, a float.
use netdecimal_core::json::WriteError;
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};

#[path = "../tests/common/stj_tree.rs"]
mod stj_tree;

#[derive(Default)]
struct Count {
    cases: u64,
    skipped: u64,
    wrong: u64,
    first: Vec<String>,
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = args.get(1).expect("RUN_DIR");
    let version = args.get(2).map_or("8.0.34", String::as_str);
    let core3 = args.get(3).is_some_and(|a| a == "core3");
    let cases = std::fs::File::open(format!("{dir}/cases.jsonl")).expect("cases.jsonl");
    let outs = std::fs::File::open(format!("{dir}/out_{version}.txt")).expect("out file");
    let mut outs = BufReader::new(outs).lines();
    let mut by_category: BTreeMap<String, Count> = BTreeMap::new();
    let child = std::thread::Builder::new()
        .stack_size(512 << 20)
        .spawn(move || {
            for line in BufReader::with_capacity(1 << 20, cases).lines() {
                let line = line.unwrap();
                let want = outs.next().expect("fewer answers than cases").unwrap();
                let mut de = serde_json::Deserializer::from_str(&line);
                de.disable_recursion_limit();
                let case = Value::deserialize(&mut de).unwrap();
                let [set, tree, category] = [&case[0], &case[1], &case[2]];
                let (set, category) = (set.as_str().unwrap(), category.as_str().unwrap());
                let count = by_category.entry(category.to_string()).or_default();
                count.cases += 1;
                let expressible = matches!(set, "default" | "string")
                    && category != "bigint"
                    && !beyond_long(tree);
                if !expressible || want == "UNSUPPORTED" || want.starts_with("BUILD") {
                    count.skipped += 1;
                    continue;
                }
                let got = stj_tree::answer(set, tree, core3);
                if core3 && got == Err(WriteError::Unsupported) {
                    count.skipped += 1;
                    continue;
                }
                if core3 && want.starts_with("ERR") && stj_tree::has_lone_surrogate(tree) {
                    count.skipped += 1;
                    continue;
                }
                let ok = match (want.strip_prefix("OK:"), &got) {
                    (Some(b64), Ok(bytes)) => stj_tree::base64_decode(b64) == *bytes,
                    (None, Err(_)) => true,
                    _ => false,
                };
                if !ok {
                    count.wrong += 1;
                    if count.first.len() < 3 {
                        let shown = match &got {
                            Ok(b) => String::from_utf8_lossy(b)
                                .chars()
                                .take(100)
                                .collect::<String>(),
                            Err(e) => format!("ERR {e}"),
                        };
                        count.first.push(format!(
                            "{set} {}\n    want {}\n    got  {shown}",
                            tree.to_string().chars().take(120).collect::<String>(),
                            &want[..want.len().min(140)]
                        ));
                    }
                }
            }
            assert!(outs.next().is_none(), "more answers than cases");
            by_category
        });
    let by_category = child.unwrap().join().unwrap();
    let (mut cases, mut skipped, mut wrong) = (0, 0, 0);
    println!(
        "{:28}{:>12}{:>12}{:>10}",
        "category", "cases", "skipped", "wrong"
    );
    for (category, c) in &by_category {
        println!(
            "{category:28}{:>12}{:>12}{:>10}",
            c.cases, c.skipped, c.wrong
        );
        for f in &c.first {
            println!("  {f}");
        }
        cases += c.cases;
        skipped += c.skipped;
        wrong += c.wrong;
    }
    println!(
        "\n{cases} cases, {skipped} skipped, {} replayed, {wrong} wrong (.NET {version}{})",
        cases - skipped,
        if core3 { ", core3" } else { "" }
    );
    std::process::exit(i32::from(wrong != 0));
}

/// An integer outside `long`: the oracle builds a BigInteger for it.
fn beyond_long(v: &Value) -> bool {
    let a = v.as_array().unwrap();
    match a[0].as_str().unwrap() {
        "i" => a[1].as_str().unwrap().parse::<i64>().is_err(),
        "a" => a[1].as_array().unwrap().iter().any(beyond_long),
        "o" => a[1].as_array().unwrap().iter().any(|p| beyond_long(&p[1])),
        _ => false,
    }
}
