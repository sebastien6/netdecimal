//! The System.Text.Json reader against answers recorded from real .NET (testdata/dotnet/read-stj-dotnet.tsv.gz, recorded by netdecimal-bench from `Utf8JsonReader` on .NET 8;
//! no .NET is needed here).
//!
//! One row per case: category, base64 of the input bytes, `OK:<base64 of the events>` or `ERR`, and `DIFF` when another runtime (.NET Core 3.1 to 6, on `TryGetDouble`) answered differently.
#![cfg(feature = "json")]

use flate2::read::GzDecoder;
use std::io::Read;

mod common;
use common::stj_read::{check, Verdict};
use common::stj_tree::base64_decode;

/// The text of a number that every runtime from .NET Core 3.1 to 11 converts to a double one unit in the last place away from the nearest one.
const DOTNET_DOUBLE_ROUNDING_BUGS: [&str; 1] = ["[-9777243666452067328.0]"];

fn rows() -> Vec<(String, Vec<u8>, String, bool)> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../testdata/dotnet/read-stj-dotnet.tsv.gz"
    );
    let mut text = String::new();
    GzDecoder::new(std::fs::File::open(path).unwrap())
        .read_to_string(&mut text)
        .unwrap();
    text.lines()
        .map(|line| {
            let mut c = line.split('\t');
            let category = c.next().unwrap().to_string();
            let input = base64_decode(c.next().unwrap());
            let want = c.next().unwrap().to_string();
            (category, input, want, c.next() == Some("DIFF"))
        })
        .collect()
}

fn replay(floats: bool) -> (usize, usize) {
    let (mut replayed, mut refused) = (0, 0);
    let mut wrong = Vec::new();
    for (category, input, want, diff) in rows() {
        if floats
            && (diff
                || DOTNET_DOUBLE_ROUNDING_BUGS
                    .iter()
                    .any(|b| b.as_bytes() == input))
        {
            continue;
        }
        replayed += 1;
        match check(&input, &want, floats) {
            Verdict::Same => {}
            Verdict::Refused => refused += 1,
            Verdict::Wrong { theirs, ours } => wrong.push(format!(
                "{category} {:?}\n   .NET {}\n   core {}",
                String::from_utf8_lossy(&input)
                    .chars()
                    .take(80)
                    .collect::<String>(),
                theirs.chars().take(100).collect::<String>(),
                ours.chars().take(100).collect::<String>()
            )),
        }
    }
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong[..wrong.len().min(8)].join("\n")
    );
    (replayed, refused)
}

#[test]
fn recorded_utf8_json_reader_answers_as_decimals() {
    let (replayed, refused) = replay(false);
    assert!(replayed > 57_000, "{replayed}");
    assert!(refused > 5_000, "{refused}"); // lone surrogates, numbers beyond a decimal, bytes that are not UTF-8
}

#[test]
fn recorded_utf8_json_reader_answers_as_doubles() {
    let (replayed, _) = replay(true);
    assert!(replayed > 57_000, "{replayed}");
}
