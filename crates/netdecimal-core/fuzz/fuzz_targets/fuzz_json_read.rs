#![no_main]
use libfuzzer_sys::fuzz_target;
use netdecimal_core::json::{parse, Error, ParseError, ReadOptions, WriteOptions, Writer};
use netdecimal_core_fuzz::{write, Build, Value};

/// How deep the text nests (brackets outside strings are not counted exactly: this is an upper bound that is good enough to skip serde_json's own limit).
fn nesting(text: &str) -> usize {
    let (mut depth, mut max) = (0usize, 0usize);
    for c in text.bytes() {
        match c {
            b'[' | b'{' => {
                depth += 1;
                max = max.max(depth);
            }
            b']' | b'}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    max
}

fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Float(x), Value::Float(y)) => x.to_bits() == y.to_bits(),
        (Value::Dec(x), Value::Dec(y)) => x == y,
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(p, q)| p.0 == q.0 && same(&p.1, &q.1))
        }
        (Value::Int(x), Value::Int(y)) => x == y,
        (Value::BigInt(x), Value::BigInt(y)) => x == y,
        (Value::Str(x), Value::Str(y)) => x == y,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Null, Value::Null) => true,
        _ => false,
    }
}

// Any text, both number modes: no panic. The verdict agrees with serde_json (a second opinion on what valid JSON is): a text we accept, serde_json accepts;
// a text serde_json accepts, we accept, except for a number that is beyond 96 bits or beyond a double (or a nesting beyond ours). What we read, written back
// and read again, gives the same tree (decimals with their scale, up to the ".0" that the writer adds to a whole value).
fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    for floats in [false, true] {
        let ours = parse(text, ReadOptions { floats }, &mut Build);
        let body = text.strip_prefix('\u{feff}').unwrap_or(text);
        let shallow = nesting(body) < 100;
        if shallow {
            let theirs = serde_json::from_str::<serde_json::Value>(body);
            match (&ours, &theirs) {
                (Ok(_), Err(e)) => panic!("we accept what serde_json refuses ({e}): {text:?}"),
                (Err(Error::Parse(ParseError::Syntax { what, offset })), Ok(_)) => {
                    panic!("we refuse what serde_json accepts ({what} at {offset}): {text:?}")
                }
                _ => {}
            }
        }
        let Ok(tree) = ours else { continue };
        let mut w = Writer::new(WriteOptions::default(), 64);
        write(&mut w, &tree);
        let again = parse(
            std::str::from_utf8(w.bytes()).expect("the writer makes UTF-8"),
            ReadOptions { floats },
            &mut Build,
        );
        let Ok(again) = again else {
            panic!(
                "the writer's text is not read back: {:?} from {text:?}",
                String::from_utf8_lossy(w.bytes())
            )
        };
        // A whole decimal is written with ".0": it comes back with a scale of 1, or of 0 when the digits fill the 29 places (as .NET reads it).
        assert!(
            normalized_same(&tree, &again),
            "{text:?} -> {:?}",
            String::from_utf8_lossy(w.bytes())
        );
    }
});

fn normalized_same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Dec(x), Value::Dec(y)) => {
            x.compare(y).is_eq() && (y.scale() == x.scale().max(1) || y.scale() == x.scale())
        }
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(p, q)| normalized_same(p, q))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len()
                && x.iter()
                    .zip(y)
                    .all(|(p, q)| p.0 == q.0 && normalized_same(&p.1, &q.1))
        }
        _ => same(a, b),
    }
}
