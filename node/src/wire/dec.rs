//! `loads`: JSON text to JavaScript values, keeping every number with a fraction or exponent as an exact decimal. The scanner
//! follows `rust/wire/dec.rs` (the Python binding); only the construction of values differs.
use super::{decimal_bits, MAX_DEPTH, MAX_SAFE_INTEGER};
use napi::bindgen_prelude::*;
use napi::Env;

pub struct Dec<'t, 'a> {
    env: &'a Env,
    b: &'t [u8],
    i: usize,
    as_float: bool,
    decimal: Function<'a, BigInt, Unknown<'a>>,
    big: Function<'a, String, Unknown<'a>>,
    map: Option<Function<'a, Array<'a>, Unknown<'a>>>,
}

fn unknown<'a, T: ToNapiValue>(env: &'a Env, v: T) -> Result<Unknown<'a>> {
    v.into_unknown(env)
}

impl<'t, 'a> Dec<'t, 'a> {
    pub fn new(
        env: &'a Env,
        text: &'t str,
        as_float: bool,
        decimal: Function<'a, BigInt, Unknown<'a>>,
        big: Function<'a, String, Unknown<'a>>,
        map: Option<Function<'a, Array<'a>, Unknown<'a>>>,
    ) -> Self {
        let b = text.as_bytes();
        let i = if b.starts_with(&[0xEF, 0xBB, 0xBF]) {
            3
        } else {
            0
        };
        Dec {
            env,
            b,
            i,
            as_float,
            decimal,
            big,
            map,
        }
    }

    fn fail<T>(&self, what: &str) -> Result<T> {
        Err(Error::from_reason(format!(
            "ND_JSON invalid JSON: {what} at byte {}",
            self.i
        )))
    }

    fn ws(&mut self) {
        while let Some(c) = self.b.get(self.i) {
            if matches!(c, b' ' | b'\t' | b'\n' | b'\r') {
                self.i += 1;
            } else {
                break;
            }
        }
    }

    pub fn document(&mut self) -> Result<Unknown<'a>> {
        self.ws();
        let v = self.value(0)?;
        self.ws();
        if self.i != self.b.len() {
            return self.fail("extra data after the value");
        }
        Ok(v)
    }

    fn literal(&mut self, word: &[u8]) -> bool {
        if self.b[self.i..].starts_with(word) {
            self.i += word.len();
            true
        } else {
            false
        }
    }

    fn value(&mut self, depth: usize) -> Result<Unknown<'a>> {
        if depth > MAX_DEPTH {
            return self.fail("structure too deep");
        }
        let env = self.env;
        match self.b.get(self.i) {
            None => self.fail("unexpected end"),
            Some(b'{') => self.object(depth),
            Some(b'[') => self.array(depth),
            Some(b'"') => {
                let s = self.raw_string()?;
                unknown(env, s.as_ref())
            }
            Some(b't') if self.literal(b"true") => unknown(env, true),
            Some(b'f') if self.literal(b"false") => unknown(env, false),
            Some(b'n') if self.literal(b"null") => unknown(env, Null),
            Some(b'-' | b'0'..=b'9') => self.number(),
            Some(b'N' | b'I') => self.fail("NaN and Infinity are not allowed"),
            Some(_) => self.fail("unexpected character"),
        }
    }

    /// Reads `"key": value` pairs up to the closing brace, calling `add` for each.
    fn members(
        &mut self,
        depth: usize,
        mut add: impl FnMut(&str, Unknown<'a>) -> Result<()>,
    ) -> Result<()> {
        self.i += 1;
        self.ws();
        if self.b.get(self.i) == Some(&b'}') {
            self.i += 1;
            return Ok(());
        }
        loop {
            self.ws();
            if self.b.get(self.i) != Some(&b'"') {
                return self.fail("expected a string key");
            }
            let k = self.raw_string()?;
            self.ws();
            if self.b.get(self.i) != Some(&b':') {
                return self.fail("expected ':'");
            }
            self.i += 1;
            self.ws();
            let v = self.value(depth + 1)?;
            add(&k, v)?;
            self.ws();
            match self.b.get(self.i) {
                Some(b',') => self.i += 1,
                Some(b'}') => {
                    self.i += 1;
                    return Ok(());
                }
                _ => return self.fail("expected ',' or '}'"),
            }
        }
    }

    fn object(&mut self, depth: usize) -> Result<Unknown<'a>> {
        let env = self.env;
        if let Some(map) = self.map {
            let mut pairs = Vec::new();
            self.members(depth, |k, v| {
                let mut pair = env.create_array(2)?;
                pair.set(0, k)?;
                pair.set(1, v)?;
                pairs.push(pair);
                Ok(())
            })?;
            let mut all = env.create_array(pairs.len() as u32)?;
            for (i, p) in pairs.into_iter().enumerate() {
                all.set(i as u32, p)?;
            }
            return map.call(all); // `new Map` keeps the last value of a repeated key, at its first position
        }
        let mut o = Object::new(env)?;
        self.members(depth, |k, v| {
            if k == "__proto__" {
                // An assignment would replace the prototype: define an own property instead.
                o.define_properties(&[Property::new()
                    .with_utf8_name(k)?
                    .with_value(&v)
                    .with_property_attributes(
                        PropertyAttributes::Writable
                            | PropertyAttributes::Enumerable
                            | PropertyAttributes::Configurable,
                    )])
            } else {
                o.set(k, v) // a repeated key keeps the last value, at the first position (as Newtonsoft)
            }
        })?;
        unknown(env, o)
    }

    fn array(&mut self, depth: usize) -> Result<Unknown<'a>> {
        let env = self.env;
        let mut items = Vec::new();
        self.i += 1;
        self.ws();
        if self.b.get(self.i) == Some(&b']') {
            self.i += 1;
            return unknown(env, env.create_array(0)?);
        }
        loop {
            self.ws();
            items.push(self.value(depth + 1)?);
            self.ws();
            match self.b.get(self.i) {
                Some(b',') => self.i += 1,
                Some(b']') => {
                    self.i += 1;
                    let mut all = env.create_array(items.len() as u32)?;
                    for (i, v) in items.into_iter().enumerate() {
                        all.set(i as u32, v)?;
                    }
                    return unknown(env, all);
                }
                _ => return self.fail("expected ',' or ']'"),
            }
        }
    }

    /// Reads a string (the cursor is on the opening quote); borrowed from the input when it has no escape.
    fn raw_string(&mut self) -> Result<std::borrow::Cow<'t, str>> {
        let b = self.b;
        let start = self.i + 1;
        let mut j = start;
        while j < b.len() && b[j] != b'"' && b[j] != b'\\' && b[j] >= 0x20 {
            j += 1;
        }
        match b.get(j) {
            Some(b'"') => {
                self.i = j + 1;
                // The whole input is valid UTF-8 and the quote is ASCII, so the slice is valid.
                Ok(std::borrow::Cow::Borrowed(
                    std::str::from_utf8(&b[start..j])
                        .map_err(|_| Error::from_reason("ND_JSON invalid UTF-8"))?,
                ))
            }
            Some(b'\\') => {
                let mut s = String::from_utf8_lossy(&b[start..j]).into_owned();
                self.i = j;
                loop {
                    let c = match b.get(self.i) {
                        None => return self.fail("unterminated string"),
                        Some(c) => *c,
                    };
                    match c {
                        b'"' => {
                            self.i += 1;
                            return Ok(std::borrow::Cow::Owned(s));
                        }
                        b'\\' => {
                            self.i += 1;
                            let e = b.get(self.i).copied();
                            self.i += 1;
                            match e {
                                Some(b'"') => s.push('"'),
                                Some(b'\\') => s.push('\\'),
                                Some(b'/') => s.push('/'),
                                Some(b'b') => s.push('\u{8}'),
                                Some(b'f') => s.push('\u{c}'),
                                Some(b'n') => s.push('\n'),
                                Some(b'r') => s.push('\r'),
                                Some(b't') => s.push('\t'),
                                Some(b'u') => {
                                    let hi = self.hex4()?;
                                    let cp = if (0xD800..0xDC00).contains(&hi) {
                                        if b.get(self.i) == Some(&b'\\')
                                            && b.get(self.i + 1) == Some(&b'u')
                                        {
                                            self.i += 2;
                                            let lo = self.hex4()?;
                                            if !(0xDC00..0xE000).contains(&lo) {
                                                return self.fail("lone surrogate");
                                            }
                                            0x10000 + ((hi - 0xD800) << 10) + (lo - 0xDC00)
                                        } else {
                                            return self.fail("lone surrogate");
                                        }
                                    } else if (0xDC00..0xE000).contains(&hi) {
                                        return self.fail("lone surrogate");
                                    } else {
                                        hi
                                    };
                                    s.push(char::from_u32(cp).unwrap_or('\u{fffd}'));
                                }
                                _ => return self.fail("bad escape"),
                            }
                        }
                        c if c < 0x20 => return self.fail("control character in string"),
                        _ => {
                            let st = self.i;
                            while self.i < b.len()
                                && b[self.i] != b'"'
                                && b[self.i] != b'\\'
                                && b[self.i] >= 0x20
                            {
                                self.i += 1;
                            }
                            s.push_str(&String::from_utf8_lossy(&b[st..self.i]));
                        }
                    }
                }
            }
            None => self.fail("unterminated string"),
            Some(_) => {
                self.i = j;
                self.fail("control character in string")
            }
        }
    }

    fn hex4(&mut self) -> Result<u32> {
        let Some(h) = self.b.get(self.i..self.i + 4) else {
            return self.fail("bad \\u escape");
        };
        let mut v = 0u32;
        for c in h {
            v = v * 16
                + (*c as char)
                    .to_digit(16)
                    .map_or_else(|| Err(()), Ok)
                    .or_else(|()| self.fail("bad \\u escape"))?;
        }
        self.i += 4;
        Ok(v)
    }

    fn number(&mut self) -> Result<Unknown<'a>> {
        let b = self.b;
        let start = self.i;
        let mut j = start;
        if b.get(j) == Some(&b'-') {
            j += 1;
        }
        match b.get(j) {
            Some(b'0') => j += 1,
            Some(b'1'..=b'9') => {
                while matches!(b.get(j), Some(b'0'..=b'9')) {
                    j += 1;
                }
            }
            _ => {
                self.i = j;
                return self.fail("bad number");
            }
        }
        let mut frac = false;
        if b.get(j) == Some(&b'.') {
            frac = true;
            j += 1;
            let d = j;
            while matches!(b.get(j), Some(b'0'..=b'9')) {
                j += 1;
            }
            if j == d {
                self.i = j;
                return self.fail("bad number");
            }
        }
        if matches!(b.get(j), Some(b'e' | b'E')) {
            frac = true;
            j += 1;
            if matches!(b.get(j), Some(b'+' | b'-')) {
                j += 1;
            }
            let d = j;
            while matches!(b.get(j), Some(b'0'..=b'9')) {
                j += 1;
            }
            if j == d {
                self.i = j;
                return self.fail("bad number");
            }
        }
        self.i = j;
        // The bytes are ASCII digits, signs, '.', 'e' and 'E'.
        let text = std::str::from_utf8(&b[start..j])
            .map_err(|_| Error::from_reason("ND_JSON invalid UTF-8"))?;
        let env = self.env;
        if !frac {
            return match text.parse::<i64>() {
                Ok(v) if v.unsigned_abs() <= MAX_SAFE_INTEGER as u64 => unknown(env, v as f64),
                _ => self.big.call(text.to_string()),
            };
        }
        if self.as_float {
            let v: f64 = text
                .parse()
                .map_err(|_| Error::from_reason("ND_JSON bad number"))?;
            if v.is_infinite() {
                return Err(Error::from_reason("ND_OVERFLOW"));
            }
            return unknown(env, v);
        }
        self.decimal.call(decimal_bits(text)?)
    }
}
