//! Shared by the recorded-vector test and the example that replays millions of cases: a tagged tree of the .NET oracle (netdecimal-bench) written through the
//! `System.Text.Json` style of the core writer.
#![allow(dead_code)]

use netdecimal_core::json::{DateTime, StjOptions, WriteError, Writer, Zone};
use netdecimal_core::Decimal;
use serde_json::Value;

pub fn units(v: &Value) -> String {
    let u: Vec<u16> = v
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_u64().unwrap() as u16)
        .collect();
    String::from_utf16_lossy(&u)
}

pub fn has_date_only(v: &Value) -> bool {
    let a = v.as_array().unwrap();
    match a[0].as_str().unwrap() {
        "do" => true,
        "a" => a[1].as_array().unwrap().iter().any(has_date_only),
        "o" => a[1]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| has_date_only(&p[1])),
        _ => false,
    }
}

pub fn write(w: &mut Writer, v: &Value) {
    let a = v.as_array().unwrap();
    let int = |i: usize| a[i].as_i64().unwrap();
    match a[0].as_str().unwrap() {
        "n" => w.null(),
        "b" => w.boolean(a[1].as_bool().unwrap()),
        "i" => w.integer_text(a[1].as_str().unwrap()),
        "f" => w.float(f64::from_bits(
            u64::from_str_radix(a[1].as_str().unwrap(), 16).unwrap(),
        )),
        "g" => w.single(f32::from_bits(
            u32::from_str_radix(a[1].as_str().unwrap(), 16).unwrap(),
        )),
        "d" => w.decimal(&a[1].as_str().unwrap().parse::<Decimal>().unwrap()),
        "s" => w.string(&units(&a[1])),
        "day" | "do" => w.date(int(1) as i32, int(2) as u32, int(3) as u32),
        "t" | "to" => {
            let zone = match (a[0].as_str().unwrap(), &a[8]) {
                (_, Value::Null) => Zone::None,
                ("t", z) if z.as_i64() == Some(0) => Zone::Utc,
                (_, z) => Zone::Offset(z.as_i64().unwrap() as i32),
            };
            w.datetime(&DateTime {
                year: int(1) as i32,
                month: int(2) as u32,
                day: int(3) as u32,
                hour: int(4) as u32,
                minute: int(5) as u32,
                second: int(6) as u32,
                ticks: int(7) as u32,
                zone,
            });
        }
        "a" => {
            w.begin_array();
            for x in a[1].as_array().unwrap() {
                write(w, x);
            }
            w.end_array();
        }
        "o" => {
            w.begin_object();
            for p in a[1].as_array().unwrap() {
                w.key(&units(&p[0]));
                write(w, &p[1]);
            }
            w.end_object();
        }
        other => panic!("unknown tag {other}"),
    }
}

/// The answer of the writer in the form of the recorded one.
pub fn answer(set: &str, tree: &Value, core3: bool) -> Result<Vec<u8>, WriteError> {
    let mut w = Writer::stj(
        StjOptions {
            date_only: has_date_only(tree),
            core3,
            numbers_as_strings: set == "string",
        },
        64,
    );
    write(&mut w, tree);
    w.finish()
}

/// Whether a string of the tree holds a lone surrogate: a Rust `&str` cannot, the bindings write U+FFFD for it as .NET 6 and later do.
pub fn has_lone_surrogate(v: &Value) -> bool {
    let a = v.as_array().unwrap();
    let lone = |u: &Value| {
        let units: Vec<u16> = u
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_u64().unwrap() as u16)
            .collect();
        char::decode_utf16(units).any(|r| r.is_err())
    };
    match a[0].as_str().unwrap() {
        "s" => lone(&a[1]),
        "a" => a[1].as_array().unwrap().iter().any(has_lone_surrogate),
        "o" => a[1]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| lone(&p[0]) || has_lone_surrogate(&p[1])),
        _ => false,
    }
}

pub fn base64_decode(s: &str) -> Vec<u8> {
    let val = |c: u8| match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        b'/' => 63,
        _ => panic!("not base64"),
    };
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let bytes: Vec<u8> = s.bytes().filter(|b| *b != b'=').collect();
    for chunk in bytes.chunks(4) {
        let mut n = 0u32;
        for (i, c) in chunk.iter().enumerate() {
            n |= u32::from(val(*c)) << (18 - 6 * i);
        }
        out.push((n >> 16) as u8);
        if chunk.len() > 2 {
            out.push((n >> 8) as u8);
        }
        if chunk.len() > 3 {
            out.push(n as u8);
        }
    }
    out
}
