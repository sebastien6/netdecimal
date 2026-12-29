//! `loads`: JSON text to JavaScript values. The scanner is the core's; this file only builds the JavaScript values.
use super::MAX_SAFE_INTEGER;
use crate::pack;
use napi::bindgen_prelude::*;
use napi::Env;
use netdecimal_core::json::{
    parse, parse_stj, Error as ReadError, ParseError, ReadOptions, Visitor,
};
use netdecimal_core::Decimal;
use std::borrow::Cow;

pub enum Members<'a> {
    Plain(Object<'a>),
    /// `[key, value]` pairs, for `new Map`.
    Pairs(Vec<Array<'a>>),
}

pub struct Builder<'a> {
    env: &'a Env,
    decimal: Function<'a, BigInt, Unknown<'a>>,
    big: Function<'a, String, Unknown<'a>>,
    map: Option<Function<'a, Array<'a>, Unknown<'a>>>,
}

fn unknown<'a, T: ToNapiValue>(env: &'a Env, v: T) -> Result<Unknown<'a>> {
    v.into_unknown(env)
}

impl<'a> Visitor<'_> for Builder<'a> {
    type Value = Unknown<'a>;
    type Array = Vec<Unknown<'a>>;
    type Object = Members<'a>;
    type Error = Error;

    fn null(&mut self) -> Result<Self::Value> {
        Null.into_unknown(self.env)
    }

    fn boolean(&mut self, value: bool) -> Result<Self::Value> {
        unknown(self.env, value)
    }

    fn integer(&mut self, text: &str, small: Option<i64>) -> Result<Self::Value> {
        match small {
            Some(v) if v.unsigned_abs() <= MAX_SAFE_INTEGER as u64 => unknown(self.env, v as f64),
            _ => self.big.call(text.to_string()),
        }
    }

    fn decimal(&mut self, value: Decimal) -> Result<Self::Value> {
        self.decimal.call(pack(value))
    }

    fn float(&mut self, value: f64) -> Result<Self::Value> {
        unknown(self.env, value)
    }

    fn string(&mut self, value: &str) -> Result<Self::Value> {
        unknown(self.env, value)
    }

    fn begin_array(&mut self) -> Result<Self::Array> {
        Ok(Vec::new())
    }

    fn array_item(&mut self, array: &mut Self::Array, item: Self::Value) -> Result<()> {
        array.push(item);
        Ok(())
    }

    fn end_array(&mut self, array: Self::Array) -> Result<Self::Value> {
        let mut all = self.env.create_array(array.len() as u32)?;
        for (i, v) in array.into_iter().enumerate() {
            all.set(i as u32, v)?;
        }
        unknown(self.env, all)
    }

    fn begin_object(&mut self) -> Result<Self::Object> {
        if self.map.is_some() {
            Ok(Members::Pairs(Vec::new()))
        } else {
            Ok(Members::Plain(Object::new(self.env)?))
        }
    }

    fn object_member(
        &mut self,
        object: &mut Self::Object,
        key: Cow<'_, str>,
        value: Self::Value,
    ) -> Result<()> {
        match object {
            Members::Pairs(pairs) => {
                let mut pair = self.env.create_array(2)?;
                pair.set(0, &*key)?;
                pair.set(1, value)?;
                pairs.push(pair);
                Ok(())
            }
            Members::Plain(o) => {
                if key == "__proto__" {
                    // An assignment would replace the prototype: define an own property instead.
                    o.define_properties(&[Property::new()
                        .with_utf8_name(&key)?
                        .with_value(&value)
                        .with_property_attributes(
                            PropertyAttributes::Writable
                                | PropertyAttributes::Enumerable
                                | PropertyAttributes::Configurable,
                        )])
                } else {
                    o.set(&*key, value) // a repeated key keeps the last value, at the first position (as Newtonsoft)
                }
            }
        }
    }

    fn end_object(&mut self, object: Self::Object) -> Result<Self::Value> {
        match object {
            Members::Plain(o) => unknown(self.env, o),
            Members::Pairs(pairs) => {
                let mut all = self.env.create_array(pairs.len() as u32)?;
                for (i, p) in pairs.into_iter().enumerate() {
                    all.set(i as u32, p)?;
                }
                // `new Map` keeps the last value of a repeated key, at its first position.
                match self.map {
                    Some(map) => map.call(all),
                    None => unknown(self.env, all),
                }
            }
        }
    }
}

pub fn loads<'a>(
    env: &'a Env,
    text: &str,
    floats: bool,
    stj: bool,
    decimal: Function<'a, BigInt, Unknown<'a>>,
    big: Function<'a, String, Unknown<'a>>,
    map: Option<Function<'a, Array<'a>, Unknown<'a>>>,
) -> Result<Unknown<'a>> {
    let mut builder = Builder {
        env,
        decimal,
        big,
        map,
    };
    let read = if stj { parse_stj } else { parse };
    match read(text, ReadOptions { floats }, &mut builder) {
        Ok(v) => Ok(v),
        Err(ReadError::Visitor(e)) => Err(e),
        Err(ReadError::Parse(e)) => Err(Error::from_reason(match e {
            ParseError::Syntax { .. } => format!("ND_JSON {e}"),
            ParseError::DecimalOverflow(_) | ParseError::FloatRange(_) => "ND_OVERFLOW".to_string(),
            ParseError::BadNumber(_) => "ND_FORMAT".to_string(),
        })),
    }
}
