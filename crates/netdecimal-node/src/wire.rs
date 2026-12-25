//! JSON as .NET writes it. The text of numbers, strings and dates comes from `rust/wire/fmt.rs`, the file the Python package
//! uses. JavaScript classifies the objects (`lower` in `ts/wire.ts`); this file walks the tree, writes and parses.
#[path = "../../netdecimal-py/src/wire/fmt.rs"]
mod fmt;

use crate::{pack, unpack};
use fmt::{write_datetime_ticks, write_decimal, write_f64, write_str, Zone};
use napi::bindgen_prelude::*;
use napi::{Env, JsString, ValueType};
use napi_derive::napi;
use netdecimal_core::Decimal;

const MAX_DEPTH: usize = 512;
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
    out: Vec<u8>,
    date_only: bool,
    core3: bool,
    lower: Lower<'a>,
}

impl<'a> Enc<'a> {
    fn string(&mut self, s: JsString) -> Result<()> {
        // Node writes a lone surrogate as U+FFFD, as .NET does in UTF-8.
        let utf8 = s.into_utf8()?;
        write_str(&mut self.out, utf8.as_str()?);
        Ok(())
    }

    fn number(&mut self, x: f64) {
        let negative_zero = x == 0.0 && x.is_sign_negative();
        if x.fract() == 0.0 && x.abs() <= MAX_SAFE_INTEGER && !negative_zero {
            self.out
                .extend_from_slice(itoa::Buffer::new().format(x as i64).as_bytes());
        } else {
            write_f64(&mut self.out, x, self.core3);
        }
    }

    fn decimal(&mut self, bits: BigInt) -> Result<()> {
        let d = unpack(&bits)?;
        write_decimal(&mut self.out, d.is_negative(), d.mantissa(), d.scale());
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
                self.out.extend_from_slice(if bool::from_unknown(v)? {
                    b"true"
                } else {
                    b"false"
                });
                Ok(())
            }
            ValueType::Null => {
                self.out.extend_from_slice(b"null");
                Ok(())
            }
            ValueType::BigInt => {
                // Decimal text of an integer of any size: JavaScript does the conversion.
                let text = v.coerce_to_string()?.into_utf8()?;
                self.out.extend_from_slice(text.as_str()?.as_bytes());
                Ok(())
            }
            ValueType::Object if v.is_array()? => self.array(Array::from_unknown(v)?, depth),
            _ => self.object(v, depth),
        }
    }

    fn array(&mut self, a: Array<'a>, depth: usize) -> Result<()> {
        self.out.push(b'[');
        for i in 0..a.len() {
            if i > 0 {
                self.out.push(b',');
            }
            // A hole reads as `undefined`, which `lower` refuses.
            let v: Unknown = item(&a, i)?;
            self.value(v, depth + 1)?;
        }
        self.out.push(b']');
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
        self.out.push(b'{');
        for i in 0..keys.len() {
            if i > 0 {
                self.out.push(b',');
            }
            let key: JsString = item(&keys, i)?;
            let v: Unknown = o.get_property(key)?;
            self.string(key)?;
            self.out.push(b':');
            self.value(v, depth + 1)?;
        }
        self.out.push(b'}');
        Ok(())
    }

    fn special(&mut self, a: Array<'a>, depth: usize) -> Result<()> {
        match item::<u32>(&a, 0)? {
            RAW => {
                let text: String = item(&a, 1)?;
                self.out.extend_from_slice(text.as_bytes());
            }
            DOUBLE => write_f64(&mut self.out, item(&a, 1)?, self.core3),
            DATE_TIME => {
                // [kind, year, month, day, hour, minute, second, ticks, zone, offset minutes]
                let zone = match item::<u32>(&a, 8)? {
                    0 => Zone::None,
                    1 => Zone::Utc,
                    _ => Zone::Offset(item(&a, 9)?),
                };
                write_datetime_ticks(
                    &mut self.out,
                    item(&a, 1)?,
                    item(&a, 2)?,
                    item(&a, 3)?,
                    item(&a, 4)?,
                    item(&a, 5)?,
                    item(&a, 6)?,
                    item(&a, 7)?,
                    zone,
                );
            }
            DATE => {
                let (y, mo, d): (i32, u32, u32) = (item(&a, 1)?, item(&a, 2)?, item(&a, 3)?);
                if self.date_only {
                    let text = format!("\"{y:04}-{mo:02}-{d:02}\"");
                    self.out.extend_from_slice(text.as_bytes());
                } else {
                    write_datetime_ticks(&mut self.out, y, mo, d, 0, 0, 0, 0, Zone::None);
                }
            }
            MAP => {
                let entries: Array = item(&a, 1)?;
                self.out.push(b'{');
                for i in 0..entries.len() {
                    if i > 0 {
                        self.out.push(b',');
                    }
                    let pair: Array = item(&entries, i)?;
                    self.string(item(&pair, 0)?)?;
                    self.out.push(b':');
                    self.value(item(&pair, 1)?, depth + 1)?;
                }
                self.out.push(b'}');
            }
            _ => return Err(Error::from_reason("ND_FORMAT")),
        }
        Ok(())
    }
}

/// The bytes Newtonsoft.Json writes for the tree.
#[napi]
pub fn dumps<'a>(
    tree: Unknown<'a>,
    date_only: bool,
    core3: bool,
    lower: Function<'a, Unknown<'a>, Unknown<'a>>,
) -> Result<Buffer> {
    let mut e = Enc {
        out: Vec::with_capacity(1 << 12),
        date_only,
        core3,
        lower,
    };
    e.value(tree, 0)?;
    Ok(e.out.into())
}

mod dec;

/// Parses JSON. `decimal` wraps the bits of a value as a `NetDecimal`, `big` turns the text of a large integer into a
/// `bigint`, and `map` (when given) builds a `Map` from `[key, value]` pairs instead of a plain object.
#[napi]
pub fn loads<'a>(
    env: &'a Env,
    data: Either<String, Buffer>,
    as_float: bool,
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
    dec::Dec::new(env, text, as_float, decimal, big, map).document()
}

fn decimal_bits(text: &str) -> Result<BigInt> {
    match text.parse::<Decimal>() {
        Ok(d) => Ok(pack(d)),
        Err(netdecimal_core::Error::Overflow) => Err(Error::from_reason("ND_OVERFLOW")),
        Err(_) => Err(Error::from_reason("ND_FORMAT")),
    }
}
