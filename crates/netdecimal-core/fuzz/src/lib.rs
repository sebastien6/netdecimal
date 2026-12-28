//! Shared by the JSON fuzz targets: a tree of values, a visitor that builds it, and a generator that writes it.
use arbitrary::{Result as ArbResult, Unstructured};
use netdecimal_core::json::{DateTime, Visitor, Writer, Zone};
use netdecimal_core::Decimal;
use std::borrow::Cow;
use std::convert::Infallible;

#[derive(Clone, Debug)]
pub enum Value {
    Null,
    Bool(bool),
    /// An integer that fits in an `i64`.
    Int(i64),
    /// The digits of an integer that does not.
    BigInt(String),
    Dec(Decimal),
    Float(f64),
    Str(String),
    Array(Vec<Value>),
    /// Members in the order of the text; a repeated key was already merged by the builder (last value, first position).
    Object(Vec<(String, Value)>),
    /// A date or a datetime: written as a string, which the reader gives back as a string.
    Date(DateTime, bool),
}

/// Builds a [`Value`] from what `parse` finds.
pub struct Build;

impl<'a> Visitor<'a> for Build {
    type Value = Value;
    type Array = Vec<Value>;
    type Object = Vec<(String, Value)>;
    type Error = Infallible;

    fn null(&mut self) -> Result<Value, Infallible> {
        Ok(Value::Null)
    }
    fn boolean(&mut self, v: bool) -> Result<Value, Infallible> {
        Ok(Value::Bool(v))
    }
    fn integer(&mut self, text: &'a str, small: Option<i64>) -> Result<Value, Infallible> {
        Ok(match small {
            Some(v) => Value::Int(v),
            None => Value::BigInt(text.to_string()),
        })
    }
    fn decimal(&mut self, v: Decimal) -> Result<Value, Infallible> {
        Ok(Value::Dec(v))
    }
    fn float(&mut self, v: f64) -> Result<Value, Infallible> {
        Ok(Value::Float(v))
    }
    fn string(&mut self, v: &str) -> Result<Value, Infallible> {
        Ok(Value::Str(v.to_string()))
    }
    fn begin_array(&mut self) -> Result<Vec<Value>, Infallible> {
        Ok(Vec::new())
    }
    fn array_item(&mut self, a: &mut Vec<Value>, v: Value) -> Result<(), Infallible> {
        a.push(v);
        Ok(())
    }
    fn end_array(&mut self, a: Vec<Value>) -> Result<Value, Infallible> {
        Ok(Value::Array(a))
    }
    fn begin_object(&mut self) -> Result<Vec<(String, Value)>, Infallible> {
        Ok(Vec::new())
    }
    fn object_member(
        &mut self,
        o: &mut Vec<(String, Value)>,
        k: Cow<'a, str>,
        v: Value,
    ) -> Result<(), Infallible> {
        match o.iter_mut().find(|(key, _)| *key == k) {
            Some(slot) => slot.1 = v,
            None => o.push((k.into_owned(), v)),
        }
        Ok(())
    }
    fn end_object(&mut self, o: Vec<(String, Value)>) -> Result<Value, Infallible> {
        Ok(Value::Object(o))
    }
}

fn string(u: &mut Unstructured<'_>) -> ArbResult<String> {
    // Short strings, with the characters that need an escape or that Newtonsoft escapes beyond the standard ones.
    const SPECIAL: [char; 14] = [
        '"',
        '\\',
        '/',
        '\n',
        '\u{0}',
        '\u{1f}',
        '\u{7f}',
        '\u{85}',
        '\u{2028}',
        '\u{2029}',
        '<',
        '&',
        '\u{10000}',
        '\u{fffd}',
    ];
    let n = u.int_in_range(0..=12)?;
    let mut s = String::new();
    for _ in 0..n {
        if u.ratio(1, 3)? {
            s.push(*u.choose(&SPECIAL)?);
        } else {
            s.push(u.arbitrary::<char>()?);
        }
    }
    Ok(s)
}

fn decimal(u: &mut Unstructured<'_>) -> ArbResult<Decimal> {
    let high: u128 = u.arbitrary()?;
    let mantissa = match u.int_in_range(0..=3)? {
        0 => u.int_in_range(0..=1000)?,
        1 => u128::from(u.arbitrary::<u64>()?),
        _ => high & ((1 << 96) - 1),
    };
    Ok(Decimal::from_parts(u.arbitrary()?, mantissa, u.int_in_range(0..=28)?).expect("in range"))
}

/// A tree of at most `depth` levels; the generator never fails except when the input runs out.
pub fn generate(u: &mut Unstructured<'_>, depth: usize) -> ArbResult<Value> {
    let kinds = if depth == 0 { 9 } else { 11 };
    Ok(match u.int_in_range(0..=kinds)? {
        0 => Value::Null,
        1 => Value::Bool(u.arbitrary()?),
        2 => Value::Int(u.arbitrary()?),
        3 => {
            // an integer of 19 to 40 digits, from digits of the input
            let n = u.int_in_range(19..=40)?;
            let mut s = String::new();
            if u.arbitrary()? {
                s.push('-');
            }
            s.push(char::from(b'1' + u.int_in_range(0..=8u8)?));
            for _ in 1..n {
                s.push(char::from(b'0' + u.int_in_range(0..=9u8)?));
            }
            match s.parse::<i64>() {
                Ok(v) => Value::Int(v),
                Err(_) => Value::BigInt(s),
            }
        }
        4 | 5 => Value::Dec(decimal(u)?),
        6 => Value::Float(match u.int_in_range(0..=5)? {
            0 => f64::NAN,
            1 => f64::INFINITY,
            2 => f64::NEG_INFINITY,
            _ => f64::from_bits(u.arbitrary()?),
        }),
        7 | 8 => Value::Str(string(u)?),
        9 => {
            let year = u.int_in_range(1..=9999)?;
            let dt = DateTime {
                year,
                month: u.int_in_range(1..=12)?,
                day: u.int_in_range(1..=28)?,
                hour: u.int_in_range(0..=23)?,
                minute: u.int_in_range(0..=59)?,
                second: u.int_in_range(0..=59)?,
                ticks: u.int_in_range(0..=9_999_999)?,
                zone: match u.int_in_range(0..=2)? {
                    0 => Zone::None,
                    1 => Zone::Utc,
                    _ => Zone::Offset(u.int_in_range(-14 * 60..=14 * 60)?),
                },
            };
            Value::Date(dt, u.arbitrary()?)
        }
        10 => {
            let n = u.int_in_range(0..=4)?;
            Value::Array(
                (0..n)
                    .map(|_| generate(u, depth - 1))
                    .collect::<ArbResult<_>>()?,
            )
        }
        _ => {
            let n = u.int_in_range(0..=4)?;
            let mut members: Vec<(String, Value)> = Vec::new();
            for _ in 0..n {
                let k = string(u)?;
                let v = generate(u, depth - 1)?;
                match members.iter_mut().find(|(key, _)| *key == k) {
                    Some(slot) => slot.1 = v,
                    None => members.push((k, v)),
                }
            }
            Value::Object(members)
        }
    })
}

/// Writes the tree with the writer, the way a binding does.
pub fn write(w: &mut Writer, v: &Value) {
    match v {
        Value::Null => w.null(),
        Value::Bool(b) => w.boolean(*b),
        Value::Int(i) => w.int(*i),
        Value::BigInt(s) => w.integer_text(s),
        Value::Dec(d) => w.decimal(d),
        Value::Float(f) => w.float(*f),
        Value::Str(s) => w.string(s),
        Value::Date(d, as_date) => {
            if *as_date {
                w.date(d.year, d.month, d.day);
            } else {
                w.datetime(d);
            }
        }
        Value::Array(items) => {
            w.begin_array();
            for item in items {
                write(w, item);
            }
            w.end_array();
        }
        Value::Object(members) => {
            w.begin_object();
            for (k, item) in members {
                w.key(k);
                write(w, item);
            }
            w.end_object();
        }
    }
}
