//! The reader of the core against what `Utf8JsonReader` and `JsonDocument` answered (netdecimal-bench, `tools/stj_oracle`): shared by the recorded-vector test and the
//! `stj_read_replay` example.
#![allow(dead_code)] // each test binary uses part of this module
use netdecimal_core::json::{parse_stj, Error, ParseError, ReadOptions, Visitor};
use netdecimal_core::Decimal;
use std::borrow::Cow;
use std::str::FromStr;

use super::stj_tree::base64_decode;

/// Writes the events of the oracle: `{;` `};` `[;` `];` `P<hex>;` `S<hex>;` `T;` `F;` `Z;` `N<decimal>;`.
pub struct Events;

fn hex16(s: &str) -> String {
    s.encode_utf16().map(|u| format!("{u:04x}")).collect()
}

impl<'a> Visitor<'a> for Events {
    type Value = String;
    type Array = String;
    type Object = String;
    type Error = std::convert::Infallible;
    fn null(&mut self) -> Result<String, Self::Error> {
        Ok("Z;".into())
    }
    fn boolean(&mut self, v: bool) -> Result<String, Self::Error> {
        Ok(if v { "T;" } else { "F;" }.into())
    }
    fn integer(&mut self, text: &'a str, _: Option<i64>) -> Result<String, Self::Error> {
        let d = Decimal::from_str(text).map_or_else(|_| text.to_string(), |d| d.to_string());
        Ok(format!("N{d};"))
    }
    fn decimal(&mut self, v: Decimal) -> Result<String, Self::Error> {
        Ok(format!("N{v};"))
    }
    fn float(&mut self, v: f64) -> Result<String, Self::Error> {
        Ok(format!("N{:016x};", v.to_bits()))
    }
    fn string(&mut self, v: &str) -> Result<String, Self::Error> {
        Ok(format!("S{};", hex16(v)))
    }
    fn begin_array(&mut self) -> Result<String, Self::Error> {
        Ok("[;".into())
    }
    fn array_item(&mut self, a: &mut String, v: String) -> Result<(), Self::Error> {
        a.push_str(&v);
        Ok(())
    }
    fn end_array(&mut self, mut a: String) -> Result<String, Self::Error> {
        a.push_str("];");
        Ok(a)
    }
    fn begin_object(&mut self) -> Result<String, Self::Error> {
        Ok("{;".into())
    }
    fn object_member(
        &mut self,
        o: &mut String,
        key: Cow<'a, str>,
        v: String,
    ) -> Result<(), Self::Error> {
        o.push_str(&format!("P{};", hex16(&key)));
        o.push_str(&v);
        Ok(())
    }
    fn end_object(&mut self, mut o: String) -> Result<String, Self::Error> {
        o.push_str("};");
        Ok(o)
    }
}

/// What the reader of .NET saw: the events of an `OK:` answer, or of an `ERR:` answer up to the failure.
fn events_of(want: &str) -> (bool, String) {
    if let Some(b64) = want.strip_prefix("OK:") {
        (true, String::from_utf8(base64_decode(b64)).unwrap())
    } else {
        let b64 = want.rsplit(':').next().unwrap_or("");
        (false, String::from_utf8(base64_decode(b64)).unwrap())
    }
}

/// True when every event of `ours` is the event of `theirs` (numbers: the decimal value, when .NET could convert it).
fn same_events(theirs: &str, ours: &str, floats: bool) -> bool {
    let (a, b): (Vec<&str>, Vec<&str>) = (theirs.split(';').collect(), ours.split(';').collect());
    a.len() == b.len()
        && a.iter().zip(&b).all(|(x, y)| match x.strip_prefix('N') {
            Some(n) => {
                let key = if floats
                    && n.split('|')
                        .next()
                        .is_some_and(|raw| raw.contains(['.', 'e', 'E']))
                {
                    "f="
                } else {
                    "d="
                };
                let d = n
                    .split('|')
                    .find_map(|p| p.strip_prefix(key))
                    .unwrap_or("x");
                d == "x" || y.strip_prefix('N') == Some(d)
            }
            None => x == y,
        })
}

/// A string or a name that .NET read but could not give as a string (`x`), or a number it could not convert to a decimal.
fn has_unconvertible(theirs: &str) -> bool {
    theirs.split(';').any(|e| {
        matches!(e, "Sx" | "Px") || (e.starts_with('N') && e.split('|').any(|p| p == "d=x"))
    })
}

/// The refusals that are about a value .NET read but cannot convert: a lone surrogate, a number beyond a decimal, bytes that are not UTF-8.
fn explained(refusal: &Option<Error<std::convert::Infallible>>) -> bool {
    match refusal {
        Some(Error::Parse(ParseError::Syntax { what, .. })) => what.contains("surrogate"),
        Some(Error::Parse(
            ParseError::DecimalOverflow(_) | ParseError::BadNumber(_) | ParseError::FloatRange(_),
        )) => true,
        // The input is not UTF-8 (a Rust `str` cannot hold it): in a string, .NET reads the bytes and only `GetString` throws.
        None => true,
        _ => false,
    }
}

/// The verdict on one case.
pub enum Verdict {
    /// The same events, or both refuse.
    Same,
    /// The core refuses what .NET reads but cannot convert (a lone surrogate, a number beyond a decimal, bytes that are not UTF-8).
    Refused,
    /// A difference: what .NET did and what the core did.
    Wrong { theirs: String, ours: String },
}

/// Compares the core with the answer of .NET (`OK:<base64 of the events>` or `ERR:...`) for the input.
pub fn check(input: &[u8], want: &str, floats: bool) -> Verdict {
    let (accepted, theirs) = events_of(want);
    let ours: Result<String, Option<Error<std::convert::Infallible>>> =
        match std::str::from_utf8(input) {
            Ok(text) => parse_stj(text, ReadOptions { floats }, &mut Events).map_err(Some),
            Err(_) => Err(None),
        };
    match (&ours, accepted) {
        (Ok(events), true) if same_events(&theirs, events, floats) => Verdict::Same,
        (Err(_), false) => Verdict::Same,
        (Err(refusal), true) if has_unconvertible(&theirs) && explained(refusal) => {
            Verdict::Refused
        }
        _ => Verdict::Wrong {
            theirs: format!("{} {theirs}", if accepted { "accepts" } else { "refuses" }),
            ours: match &ours {
                Ok(e) => format!("accepts {e}"),
                Err(Some(Error::Parse(p))) => format!("refuses: {p}"),
                Err(_) => "refuses".to_string(),
            },
        },
    }
}
