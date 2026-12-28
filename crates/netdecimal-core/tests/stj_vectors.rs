//! The `System.Text.Json` writer against answers recorded from real .NET (testdata/dotnet/wire-stj-dotnet.tsv.gz, recorded by netdecimal-bench from .NET 8; no .NET is needed here).
//!
//! One row per case: option set, tagged tree, the answer of .NET 8 (`OK:<base64>` or `ERR:<exception type>`), then `version=answer` for every other runtime that answered differently.
//! .NET 3.1 is replayed with `core3`; .NET 9 differs on a few doubles that it writes with their shortest digits (listed in `KNOWN_DIFFERENT_RUNTIMES`), the other runtimes
//! are identical to .NET 8 on these cases.
#![cfg(feature = "json")]

use flate2::read::GzDecoder;
use netdecimal_core::json::WriteError;
use serde::Deserialize;
use serde_json::Value;
use std::io::Read;

mod common;
use common::stj_tree::{answer, base64_decode, has_lone_surrogate};

/// Runtimes whose differing answers are not replayed: .NET 9 writes `2^-25` and `2^-958` (and their neighbours) with 16 digits where 3.1, 6, 7, 8, 10 and 11 write 17.
const KNOWN_DIFFERENT_RUNTIMES: [&str; 1] = ["9.0.23"];

fn check(set: &str, tree: &Value, want: &str, core3: bool, what: &str, wrong: &mut Vec<String>) {
    if core3 && want.starts_with("ERR") && has_lone_surrogate(tree) {
        return; // .NET Core 3.1 refuses a lone surrogate in a property name (ArgumentException); the string has none to give
    }
    let got = answer(set, tree, core3);
    if core3 && got == Err(WriteError::Unsupported) {
        return; // a float on .NET Core 3.x: not imitated (see Writer::single)
    }
    let ok = match (want.strip_prefix("OK:"), &got) {
        (Some(b64), Ok(bytes)) => base64_decode(b64) == *bytes,
        (None, Err(_)) => true,
        _ => false,
    };
    if !ok
        && wrong.len()
            < std::env::var("STJ_SHOW")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(12)
    {
        let shown = match &got {
            Ok(b) => String::from_utf8_lossy(b)
                .chars()
                .take(80)
                .collect::<String>(),
            Err(e) => format!("ERR {e}"),
        };
        wrong.push(format!(
            "{what} {set} {}\n   want {}\n   got  {shown}",
            tree.to_string().chars().take(100).collect::<String>(),
            &want[..want.len().min(120)]
        ));
    } else if !ok {
        wrong.push(String::new());
    }
}

#[test]
fn recorded_system_text_json_output() {
    // The depth cases nest 1000 levels: the recursion of this test needs more than the 2 MiB of a test thread.
    std::thread::Builder::new()
        .stack_size(512 << 20)
        .spawn(replay)
        .unwrap()
        .join()
        .unwrap();
}

fn replay() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../testdata/dotnet/wire-stj-dotnet.tsv.gz"
    );
    let mut text = String::new();
    GzDecoder::new(std::fs::File::open(path).unwrap())
        .read_to_string(&mut text)
        .unwrap();
    let (mut rows, mut core3_rows) = (0usize, 0usize);
    let mut wrong = Vec::new();
    for line in text.lines() {
        let mut cols = line.split('\t');
        let set = cols.next().unwrap();
        let mut de = serde_json::Deserializer::from_str(cols.next().unwrap());
        de.disable_recursion_limit(); // the depth cases go to 1000 levels
        let tree = Value::deserialize(&mut de).unwrap();
        let reference = cols.next().unwrap();
        let others: Vec<(&str, &str)> = cols.map(|c| c.split_once('=').unwrap()).collect();
        rows += 1;
        // .NET 8, and .NET 3.1 with `core3`: the answer of 3.1 where it differs from 8, else the same one. The other runtimes are not replayed: 9 differs on a few doubles
        // (KNOWN_DIFFERENT_RUNTIMES), 6 has no converter for DateOnly, and the rest is identical to 8 on these cases.
        check(set, &tree, reference, false, "8", &mut wrong);
        match others.iter().find(|(v, _)| v.starts_with("3.1")) {
            Some((_, "UNSUPPORTED")) => {}
            Some((_, a)) => {
                core3_rows += 1;
                check(set, &tree, a, true, "3.1", &mut wrong);
            }
            None => {
                core3_rows += 1;
                check(set, &tree, reference, true, "3.1(same)", &mut wrong);
            }
        }
        let _ = KNOWN_DIFFERENT_RUNTIMES;
    }
    let failed = wrong.iter().filter(|s| !s.is_empty()).count();
    let total_failed = wrong.len();
    assert!(
        wrong.is_empty(),
        "{total_failed} of {rows} rows ({core3_rows} replayed as 3.1) differ, first {failed}:\n{}",
        wrong.join("\n")
    );
    assert!(rows > 100_000);
}
