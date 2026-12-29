//! JSON as .NET writes it. Every byte comes from the core (`netdecimal_core::json`), the same code the Python package uses.
//! JavaScript classifies the objects (`lower` in `ts/wire.ts`); this file walks the tree and calls the writer, and builds the
//! JavaScript values of `loads`.
use crate::unpack;
use napi::bindgen_prelude::*;
use napi::{Env, JsString, ValueType};
use napi_derive::napi;
use netdecimal_core::json::{DateTime, StjOptions, WriteOptions, Writer, Zone, MAX_DEPTH};

const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;

// Kinds that `lower` returns as the first item of an array.
const RAW: u32 = 1;
const DOUBLE: u32 = 2;
const DATE_TIME: u32 = 3;
const DATE: u32 = 4;
const MAP: u32 = 5;

type Lower<'a> = Function<'a, Unknown<'a>, Unknown<'a>>;

fn item<T: FromNapiValue>(a: &Array, i: u32) -> Result<T> {
    a.get::<T>(i)?
        .ok_or_else(|| Error::from_reason("ND_FORMAT"))
}

struct Enc<'a> {
    w: Writer,
    lower: Lower<'a>,
}

impl<'a> Enc<'a> {
    fn string(&mut self, s: JsString) -> Result<()> {
        // Node writes a lone surrogate as U+FFFD, as .NET does in UTF-8.
        let utf8 = s.into_utf8()?;
        self.w.string(utf8.as_str()?);
        Ok(())
    }

    fn key(&mut self, s: JsString) -> Result<()> {
        let utf8 = s.into_utf8()?;
        self.w.key(utf8.as_str()?);
        Ok(())
    }

    fn number(&mut self, x: f64) {
        let negative_zero = x == 0.0 && x.is_sign_negative();
        if x.fract() == 0.0 && x.abs() <= MAX_SAFE_INTEGER && !negative_zero {
            self.w.int(x as i64);
        } else {
            self.w.float(x);
        }
    }

    fn decimal(&mut self, bits: BigInt) -> Result<()> {
        let d = unpack(&bits)?;
        self.w.decimal(&d);
        Ok(())
    }

    fn value(&mut self, v: Unknown<'a>, depth: usize) -> Result<()> {
        if depth > MAX_DEPTH {
            return Err(Error::from_reason("ND_DEPTH"));
        }
        match v.get_type()? {
            ValueType::String => self.string(JsString::from_unknown(v)?),
            ValueType::Number => {
                self.number(f64::from_unknown(v)?);
                Ok(())
            }
            ValueType::Boolean => {
                self.w.boolean(bool::from_unknown(v)?);
                Ok(())
            }
            ValueType::Null => {
                self.w.null();
                Ok(())
            }
            ValueType::BigInt => {
                // Decimal text of an integer of any size: JavaScript does the conversion.
                let text = v.coerce_to_string()?.into_utf8()?;
                self.w.integer_text(text.as_str()?);
                Ok(())
            }
            ValueType::Object if v.is_array()? => self.array(Array::from_unknown(v)?, depth),
            _ => self.object(v, depth),
        }
    }

    fn array(&mut self, a: Array<'a>, depth: usize) -> Result<()> {
        self.w.begin_array();
        for i in 0..a.len() {
            // A hole reads as `undefined`, which `lower` refuses.
            let v: Unknown = item(&a, i)?;
            self.value(v, depth + 1)?;
        }
        self.w.end_array();
        Ok(())
    }

    /// Anything that is not a primitive or an array: `lower` says what it is, or throws for an unsupported type.
    fn object(&mut self, v: Unknown<'a>, depth: usize) -> Result<()> {
        // `lower` receives the value and returns `null` (a plain object), a `bigint` (a NetDecimal) or `[kind, ...]`.
        let copy = v;
        let what = self.lower.call(v)?;
        match what.get_type()? {
            ValueType::Null => self.plain(Object::from_unknown(copy)?, depth),
            ValueType::BigInt => self.decimal(BigInt::from_unknown(what)?),
            _ => self.special(Array::from_unknown(what)?, depth),
        }
    }

    fn plain(&mut self, o: Object<'a>, depth: usize) -> Result<()> {
        let keys = Array::from_unknown(o.get_property_names()?.to_unknown())?;
        self.w.begin_object();
        for i in 0..keys.len() {
            let key: JsString = item(&keys, i)?;
            let v: Unknown = o.get_property(key)?;
            self.key(key)?;
            self.value(v, depth + 1)?;
        }
        self.w.end_object();
        Ok(())
    }

    fn special(&mut self, a: Array<'a>, depth: usize) -> Result<()> {
        match item::<u32>(&a, 0)? {
            RAW => {
                let text: String = item(&a, 1)?;
                self.w.raw(&text);
            }
            DOUBLE => self.w.float(item(&a, 1)?),
            DATE_TIME => {
                // [kind, year, month, day, hour, minute, second, ticks, zone, offset minutes]
                let zone = match item::<u32>(&a, 8)? {
                    0 => Zone::None,
                    1 => Zone::Utc,
                    _ => Zone::Offset(item(&a, 9)?),
                };
                self.w.datetime(&DateTime {
                    year: item(&a, 1)?,
                    month: item(&a, 2)?,
                    day: item(&a, 3)?,
                    hour: item(&a, 4)?,
                    minute: item(&a, 5)?,
                    second: item(&a, 6)?,
                    ticks: item(&a, 7)?,
                    zone,
                });
            }
            DATE => self.w.date(item(&a, 1)?, item(&a, 2)?, item(&a, 3)?),
            MAP => {
                let entries: Array = item(&a, 1)?;
                self.w.begin_object();
                for i in 0..entries.len() {
                    let pair: Array = item(&entries, i)?;
                    self.key(item(&pair, 0)?)?;
                    self.value(item(&pair, 1)?, depth + 1)?;
                }
                self.w.end_object();
            }
            _ => return Err(Error::from_reason("ND_FORMAT")),
        }
        Ok(())
    }
}

/// The bytes Newtonsoft.Json writes for the tree, or with `stj` the bytes `System.Text.Json` writes (its default encoder;
/// `numbers_as_strings` is `JsonNumberHandling.WriteAsString`). `ND_REFUSED` when `System.Text.Json` would refuse a value.
#[napi]
pub fn dumps<'a>(
    tree: Unknown<'a>,
    date_only: bool,
    core3: bool,
    stj: bool,
    numbers_as_strings: bool,
    lower: Function<'a, Unknown<'a>, Unknown<'a>>,
) -> Result<Buffer> {
    let w = if stj {
        Writer::stj(
            StjOptions {
                date_only,
                core3,
                numbers_as_strings,
            },
            1 << 12,
        )
    } else {
        Writer::new(WriteOptions { date_only, core3 }, 1 << 12)
    };
    let mut e = Enc { w, lower };
    e.value(tree, 0)?;
    match e.w.finish() {
        Ok(bytes) => Ok(bytes.into()),
        Err(why) => Err(Error::from_reason(format!("ND_REFUSED {why}"))),
    }
}

mod dec;

/// Parses JSON. `decimal` wraps the bits of a value as a `NetDecimal`, `big` turns the text of a large integer into a
/// `bigint`, and `map` (when given) builds a `Map` from `[key, value]` pairs instead of a plain object.
#[napi]
pub fn loads<'a>(
    env: &'a Env,
    data: Either<String, Buffer>,
    as_float: bool,
    stj: bool,
    decimal: Function<'a, BigInt, Unknown<'a>>,
    big: Function<'a, String, Unknown<'a>>,
    map: Option<Function<'a, Array<'a>, Unknown<'a>>>,
) -> Result<Unknown<'a>> {
    let text: &str = match &data {
        Either::A(s) => s,
        Either::B(b) => std::str::from_utf8(b).map_err(|e| {
            Error::from_reason(format!("ND_JSON invalid UTF-8 at byte {}", e.valid_up_to()))
        })?,
    };
    dec::loads(env, text, as_float, stj, decimal, big, map)
}
