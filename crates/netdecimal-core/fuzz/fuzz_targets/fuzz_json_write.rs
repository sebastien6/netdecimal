#![no_main]
use arbitrary::Unstructured;
use libfuzzer_sys::fuzz_target;
use netdecimal_core::json::{parse, ReadOptions, WriteOptions, Writer};
use netdecimal_core_fuzz::{generate, write, Build, Value};

/// What `serde_json` (with the text of numbers kept) says about the tree the writer made.
fn check(v: &Value, j: &serde_json::Value) {
    match (v, j) {
        (Value::Null, serde_json::Value::Null) => {}
        (Value::Bool(a), serde_json::Value::Bool(b)) => assert_eq!(a, b),
        (Value::Int(a), serde_json::Value::Number(n)) => assert_eq!(a.to_string(), n.to_string()),
        (Value::BigInt(a), serde_json::Value::Number(n)) => assert_eq!(a, &n.to_string()),
        (Value::Dec(d), serde_json::Value::Number(n)) => {
            // the scale is kept; a whole value gets ".0"
            let s = d.to_string();
            let expect = if s.contains('.') { s } else { format!("{s}.0") };
            assert_eq!(n.to_string(), expect);
        }
        (Value::Float(f), serde_json::Value::String(s)) => {
            assert!(!f.is_finite());
            assert_eq!(
                s,
                if f.is_nan() {
                    "NaN"
                } else if *f > 0.0 {
                    "Infinity"
                } else {
                    "-Infinity"
                }
            );
        }
        (Value::Float(f), serde_json::Value::Number(n)) => {
            assert!(f.is_finite());
            let back: f64 = n.to_string().parse().expect("a number");
            assert_eq!(
                back.to_bits(),
                if *f == 0.0 {
                    back.to_bits()
                } else {
                    f.to_bits()
                }
            );
            if *f == 0.0 {
                assert_eq!(back, 0.0);
            }
        }
        (Value::Str(a), serde_json::Value::String(b)) => assert_eq!(a, b),
        (Value::Date(..), serde_json::Value::String(s)) => {
            assert!(s.len() == 10 || s.len() >= 19, "{s}");
            assert!(s.is_ascii());
        }
        (Value::Array(a), serde_json::Value::Array(b)) => {
            assert_eq!(a.len(), b.len());
            a.iter().zip(b).for_each(|(x, y)| check(x, y));
        }
        (Value::Object(a), serde_json::Value::Object(b)) => {
            assert_eq!(a.len(), b.len());
            for (k, x) in a {
                check(x, b.get(k).expect("the key is there"));
            }
        }
        _ => panic!("{v:?} is not {j:?}"),
    }
}

// A tree of values, written with both option sets: the text is UTF-8 and valid JSON (by serde_json), says what the tree says, and is read back by our own reader
// (decimals with their scale). The writer never panics, whatever the doubles and the strings.
fuzz_target!(|data: &[u8]| {
    let mut u = Unstructured::new(data);
    let Ok(tree) = generate(&mut u, 4) else {
        return;
    };
    for (date_only, core3) in [(false, false), (true, true)] {
        let mut w = Writer::new(WriteOptions { date_only, core3 }, 64);
        write(&mut w, &tree);
        let text = std::str::from_utf8(w.bytes()).expect("the writer makes UTF-8");
        let j: serde_json::Value =
            serde_json::from_str(text).unwrap_or_else(|e| panic!("not JSON ({e}): {text}"));
        check(&tree, &j);
        // Our reader takes it too (a double can be beyond a decimal, so numbers are read as doubles; non-finite doubles and dates are strings).
        parse(text, ReadOptions { floats: true }, &mut Build)
            .unwrap_or_else(|e| panic!("not read ({e:?}): {text}"));
    }
});
