//! The JSON reader: one scanner for every binding. It checks the syntax, reads strings and numbers exactly, and hands what it finds to a
//! [`Visitor`], which builds the values of the host language (a Python object, a JavaScript value, a Rust tree).

use super::MAX_DEPTH;
use crate::{Decimal, Error as DecimalError};
use std::borrow::Cow;
use std::fmt;

/// How [`parse`] reads numbers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReadOptions {
    /// A number with a fraction or an exponent becomes an `f64` instead of an exact [`Decimal`].
    pub floats: bool,
}

/// Why a text is not accepted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParseError {
    /// The text is not valid JSON: what was wrong, and the byte offset where the scanner was.
    Syntax {
        /// What was wrong (`"unexpected end"`, `"expected ',' or ']'"`...).
        what: &'static str,
        /// Byte offset in the text, after a byte order mark if there is one counted from the start of the text.
        offset: usize,
    },
    /// A number with a fraction or an exponent that needs more than 96 bits (the text of the number).
    DecimalOverflow(String),
    /// A number that is out of the range of an `f64` (only with [`ReadOptions::floats`]; the text of the number).
    FloatRange(String),
    /// A number that is valid JSON but that [`Decimal`] cannot read (the text of the number).
    BadNumber(String),
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::Syntax { what, offset } => {
                write!(f, "invalid JSON: {what} at byte {offset}")
            }
            ParseError::DecimalOverflow(text) => {
                write!(f, "number {text} does not fit in a decimal (96 bits)")
            }
            ParseError::FloatRange(text) => {
                write!(f, "number {text} is out of the range of a float")
            }
            ParseError::BadNumber(text) => write!(f, "bad number {text}"),
        }
    }
}

impl std::error::Error for ParseError {}

/// The failure of [`parse`]: the text was refused, or the visitor failed (`E` is the error type of the visitor).
#[derive(Debug)]
pub enum Error<E> {
    /// The text is not accepted.
    Parse(ParseError),
    /// A method of the visitor returned an error; it is passed on as is.
    Visitor(E),
}

impl<E> From<ParseError> for Error<E> {
    fn from(e: ParseError) -> Self {
        Error::Parse(e)
    }
}

/// Builds the values of the host language while [`parse`] reads. Values are built from the inside out: a container is created
/// empty, receives its items or members, and is closed; a scalar is handed over as read.
///
/// `'a` is the lifetime of the text, so that a key without escapes can be kept as a slice of it (for example in a cache).
pub trait Visitor<'a> {
    /// A JSON value as the host language holds it.
    type Value;
    /// An array being built.
    type Array;
    /// An object being built.
    type Object;
    /// The error of the host language (for example a Python exception).
    type Error;

    /// `null`.
    fn null(&mut self) -> Result<Self::Value, Self::Error>;
    /// `true` or `false`.
    fn boolean(&mut self, value: bool) -> Result<Self::Value, Self::Error>;
    /// A number without a fraction or an exponent: its text (digits with an optional sign), and its value when it fits in an `i64`.
    fn integer(&mut self, text: &'a str, small: Option<i64>) -> Result<Self::Value, Self::Error>;
    /// A number with a fraction or an exponent, exact (the default).
    fn decimal(&mut self, value: Decimal) -> Result<Self::Value, Self::Error>;
    /// A number with a fraction or an exponent, with [`ReadOptions::floats`].
    fn float(&mut self, value: f64) -> Result<Self::Value, Self::Error>;
    /// A string value, escapes decoded.
    fn string(&mut self, value: &str) -> Result<Self::Value, Self::Error>;
    /// Starts an array.
    fn begin_array(&mut self) -> Result<Self::Array, Self::Error>;
    /// Adds an item to the array.
    fn array_item(&mut self, array: &mut Self::Array, item: Self::Value)
        -> Result<(), Self::Error>;
    /// Ends the array and makes the value.
    fn end_array(&mut self, array: Self::Array) -> Result<Self::Value, Self::Error>;
    /// Starts an object.
    fn begin_object(&mut self) -> Result<Self::Object, Self::Error>;
    /// Adds a member to the object, in the order of the text. `key` is borrowed from the text when it has no escape. A repeated key
    /// arrives again: the visitor decides what that means (Newtonsoft keeps the last value, at the position of the first).
    fn object_member(
        &mut self,
        object: &mut Self::Object,
        key: Cow<'a, str>,
        value: Self::Value,
    ) -> Result<(), Self::Error>;
    /// Ends the object and makes the value.
    fn end_object(&mut self, object: Self::Object) -> Result<Self::Value, Self::Error>;
}

type Parsed<'a, V> = Result<<V as Visitor<'a>>::Value, Error<<V as Visitor<'a>>::Error>>;

/// Reads one JSON document.
///
/// The text is UTF-8 (a leading byte order mark is skipped). Numbers are exact: an integer goes to [`Visitor::integer`] with its
/// text, a number with a fraction or an exponent becomes a [`Decimal`] (or an `f64` with [`ReadOptions::floats`]); a decimal beyond
/// 96 bits is a [`ParseError::DecimalOverflow`]. `NaN` and `Infinity` are refused. Nesting is limited to [`MAX_DEPTH`] levels.
///
/// # Errors
///
/// [`Error::Parse`] with a [`ParseError`] (the byte offset is in it), or [`Error::Visitor`] with the error of the visitor.
pub fn parse<'a, V: Visitor<'a>>(
    text: &'a str,
    options: ReadOptions,
    visitor: &mut V,
) -> Parsed<'a, V> {
    let b = text.as_bytes();
    let i = if b.starts_with(&[0xEF, 0xBB, 0xBF]) {
        3
    } else {
        0
    };
    let mut scanner = Scanner {
        b,
        i,
        floats: options.floats,
        max_depth: MAX_DEPTH,
        stj: false,
        visitor,
    };
    scanner.document()
}

/// The nesting `System.Text.Json` accepts by default (`JsonReaderOptions.MaxDepth`, `JsonSerializerOptions.MaxDepth`): 64 arrays or objects inside each other.
pub const STJ_MAX_DEPTH: usize = 64;

/// Reads one JSON document as `Utf8JsonReader` and `JsonDocument` do with their default options (checked against .NET Core 3.1 to 11).
///
/// The same syntax as [`parse`] (no comment, no trailing comma, no `NaN`, no single quote), with what `System.Text.Json` does differently: a byte order mark is
/// refused, nesting is limited to [`STJ_MAX_DEPTH`] levels, and a number with a fraction or an exponent becomes the [`Decimal`] that `Utf8JsonReader.GetDecimal`
/// returns, which rounds the digits it cannot keep half away from zero (`decimal.Parse`, behind [`parse`], rounds a tie to even). A number that needs more than
/// 96 bits is a [`ParseError::DecimalOverflow`]. A string with an escaped lone surrogate is refused (`GetString` throws for it).
///
/// # Errors
///
/// As [`parse`].
pub fn parse_stj<'a, V: Visitor<'a>>(
    text: &'a str,
    options: ReadOptions,
    visitor: &mut V,
) -> Parsed<'a, V> {
    let mut scanner = Scanner {
        b: text.as_bytes(),
        i: 0,
        floats: options.floats,
        max_depth: STJ_MAX_DEPTH,
        stj: true,
        visitor,
    };
    scanner.document()
}

struct Scanner<'a, 'v, V> {
    b: &'a [u8],
    i: usize,
    floats: bool,
    max_depth: usize,
    stj: bool,
    visitor: &'v mut V,
}

impl<'a, V: Visitor<'a>> Scanner<'a, '_, V> {
    fn fail<T>(&self, what: &'static str) -> Result<T, Error<V::Error>> {
        Err(Error::Parse(ParseError::Syntax {
            what,
            offset: self.i,
        }))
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

    fn document(&mut self) -> Parsed<'a, V> {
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

    fn value(&mut self, depth: usize) -> Parsed<'a, V> {
        if depth > self.max_depth {
            return self.fail("structure too deep");
        }
        match self.b.get(self.i) {
            None => self.fail("unexpected end"),
            // `Utf8JsonReader` counts the container itself: the 65th one is refused, even empty.
            Some(b'{' | b'[') if self.stj && depth >= self.max_depth => {
                self.fail("structure too deep")
            }
            Some(b'{') => self.object(depth),
            Some(b'[') => self.array(depth),
            Some(b'"') => {
                let s = self.raw_string()?;
                self.visitor.string(&s).map_err(Error::Visitor)
            }
            Some(b't') if self.literal(b"true") => {
                self.visitor.boolean(true).map_err(Error::Visitor)
            }
            Some(b'f') if self.literal(b"false") => {
                self.visitor.boolean(false).map_err(Error::Visitor)
            }
            Some(b'n') if self.literal(b"null") => self.visitor.null().map_err(Error::Visitor),
            Some(b'-' | b'0'..=b'9') => self.number(),
            Some(b'N' | b'I') => self.fail("NaN and Infinity are not allowed"),
            Some(_) => self.fail("unexpected character"),
        }
    }

    fn object(&mut self, depth: usize) -> Parsed<'a, V> {
        let mut object = self.visitor.begin_object().map_err(Error::Visitor)?;
        self.i += 1;
        self.ws();
        if self.b.get(self.i) == Some(&b'}') {
            self.i += 1;
            return self.visitor.end_object(object).map_err(Error::Visitor);
        }
        loop {
            self.ws();
            if self.b.get(self.i) != Some(&b'"') {
                return self.fail("expected a string key");
            }
            let key = self.raw_string()?;
            self.ws();
            if self.b.get(self.i) != Some(&b':') {
                return self.fail("expected ':'");
            }
            self.i += 1;
            self.ws();
            let value = self.value(depth + 1)?;
            self.visitor
                .object_member(&mut object, key, value)
                .map_err(Error::Visitor)?;
            self.ws();
            match self.b.get(self.i) {
                Some(b',') => self.i += 1,
                Some(b'}') => {
                    self.i += 1;
                    return self.visitor.end_object(object).map_err(Error::Visitor);
                }
                _ => return self.fail("expected ',' or '}'"),
            }
        }
    }

    fn array(&mut self, depth: usize) -> Parsed<'a, V> {
        let mut array = self.visitor.begin_array().map_err(Error::Visitor)?;
        self.i += 1;
        self.ws();
        if self.b.get(self.i) == Some(&b']') {
            self.i += 1;
            return self.visitor.end_array(array).map_err(Error::Visitor);
        }
        loop {
            self.ws();
            let item = self.value(depth + 1)?;
            self.visitor
                .array_item(&mut array, item)
                .map_err(Error::Visitor)?;
            self.ws();
            match self.b.get(self.i) {
                Some(b',') => self.i += 1,
                Some(b']') => {
                    self.i += 1;
                    return self.visitor.end_array(array).map_err(Error::Visitor);
                }
                _ => return self.fail("expected ',' or ']'"),
            }
        }
    }

    /// Reads a string (the cursor is on the opening quote); borrowed from the input when it has no escape.
    fn raw_string(&mut self) -> Result<Cow<'a, str>, Error<V::Error>> {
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
                match std::str::from_utf8(&b[start..j]) {
                    Ok(t) => Ok(Cow::Borrowed(t)),
                    Err(_) => self.fail("invalid UTF-8"),
                }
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
                            return Ok(Cow::Owned(s));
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

    fn hex4(&mut self) -> Result<u32, Error<V::Error>> {
        let Some(h) = self.b.get(self.i..self.i + 4) else {
            return self.fail("bad \\u escape");
        };
        let mut v = 0u32;
        for c in h {
            match (*c as char).to_digit(16) {
                Some(d) => v = v * 16 + d,
                None => return self.fail("bad \\u escape"),
            }
        }
        self.i += 4;
        Ok(v)
    }

    fn number(&mut self) -> Parsed<'a, V> {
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
        let Ok(text) = std::str::from_utf8(&b[start..j]) else {
            return self.fail("invalid UTF-8");
        };
        if !frac {
            return self
                .visitor
                .integer(text, text.parse::<i64>().ok())
                .map_err(Error::Visitor);
        }
        if self.floats {
            let Ok(v) = text.parse::<f64>() else {
                return self.fail("bad number");
            };
            if v.is_infinite() {
                return Err(Error::Parse(ParseError::FloatRange(text.to_string())));
            }
            return self.visitor.float(v).map_err(Error::Visitor);
        }
        match if self.stj {
            stj_decimal(text)
        } else {
            text.parse::<Decimal>()
        } {
            Ok(d) => self.visitor.decimal(d).map_err(Error::Visitor),
            Err(DecimalError::Overflow) => {
                Err(Error::Parse(ParseError::DecimalOverflow(text.to_string())))
            }
            Err(_) => Err(Error::Parse(ParseError::BadNumber(text.to_string()))),
        }
    }
}

/// The decimal of a number with a fraction or an exponent as `Utf8JsonReader.TryGetDecimal` reads it (measured on .NET Core 3.1 to 11).
///
/// All the digits are kept while at most 29 of them fit below 2^96. When some do not, the number is rounded once, from the digits of the text: when 29 digits fit and
/// more follow, half up on the first digit that is dropped; when the scale is above 28 (it is cut to 28), or the 29th digit does not fit, half to even (a tie goes to the
/// even digit, as in `decimal.Parse`). A number that needs more than 96 bits is an overflow.
fn stj_decimal(text: &str) -> Result<Decimal, DecimalError> {
    let (negative, rest) = match text.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, text),
    };
    let (mantissa_text, exponent) = match rest.find(['e', 'E']) {
        Some(at) => (
            &rest[..at],
            rest[at + 1..]
                .parse::<i64>()
                .unwrap_or(if rest[at + 1..].starts_with('-') {
                    i64::MIN / 4
                } else {
                    i64::MAX / 4
                }),
        ),
        None => (rest, 0),
    };
    let (int_part, frac_part) = mantissa_text.split_once('.').unwrap_or((mantissa_text, ""));
    let mut digits: Vec<u8> = int_part
        .bytes()
        .chain(frac_part.bytes())
        .map(|c| c - b'0')
        .collect();
    let scale = frac_part.len() as i64 - exponent;
    let lead = digits.iter().take_while(|d| **d == 0).count();
    digits.drain(..lead);
    let n = digits.len() as i64;
    if n == 0 {
        return Decimal::from_parts(negative, 0, scale.clamp(0, 28) as u32);
    }
    let value_of = |count: i64| {
        digits[..count as usize]
            .iter()
            .fold(0u128, |v, d| v * 10 + u128::from(*d))
    };
    let mut k = n.min(29);
    loop {
        if value_of(k) >= 1 << 96 {
            k -= 1;
            continue;
        }
        let dropped = n - k;
        let (keep, up, final_scale) = if scale - dropped > 28 {
            // Cut to a scale of 28 and round half to even, looking at every digit that goes.
            let keep = n - (scale - 28);
            if keep < 0 {
                return Decimal::from_parts(negative, 0, 28);
            }
            let at = keep as usize;
            let first = digits[at];
            let more = digits[at + 1..].iter().any(|d| *d != 0);
            let odd = keep > 0 && digits[at - 1] % 2 == 1;
            (keep, first > 5 || (first == 5 && (more || odd)), 28)
        } else if dropped == 0 {
            (k, false, scale)
        } else if k == 29 {
            // 29 digits fit and more follow: the first of the others decides.
            (k, digits[k as usize] >= 5, scale - dropped)
        } else {
            // The 29th digit does not fit (the number is above 2^96 / 10): a tie goes to the even digit.
            let at = k as usize;
            let more = digits[at + 1..].iter().any(|d| *d != 0);
            let odd = k > 0 && digits[at - 1] % 2 == 1;
            (
                k,
                digits[at] > 5 || (digits[at] == 5 && (more || odd)),
                scale - dropped,
            )
        };
        let mut value = value_of(keep) + u128::from(up);
        if value >= 1 << 96 {
            // Rounding up carried out of 96 bits: keep one digit less.
            k = keep - 1;
            if k < 0 {
                return Err(DecimalError::Overflow);
            }
            continue;
        }
        let mut final_scale = final_scale;
        while final_scale < 0 {
            value = value
                .checked_mul(10)
                .filter(|v| *v < 1 << 96)
                .ok_or(DecimalError::Overflow)?;
            final_scale += 1;
        }
        return Decimal::from_parts(negative, value, final_scale as u32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes the document back in a compact form, so a test can see what the visitor received.
    struct Show;

    impl<'a> Visitor<'a> for Show {
        type Value = String;
        type Array = Vec<String>;
        type Object = Vec<String>;
        type Error = std::convert::Infallible;

        fn null(&mut self) -> Result<String, Self::Error> {
            Ok("null".into())
        }
        fn boolean(&mut self, v: bool) -> Result<String, Self::Error> {
            Ok(v.to_string())
        }
        fn integer(&mut self, text: &'a str, small: Option<i64>) -> Result<String, Self::Error> {
            Ok(format!(
                "i{}{}",
                if small.is_some() { "s:" } else { "b:" },
                text
            ))
        }
        fn decimal(&mut self, v: Decimal) -> Result<String, Self::Error> {
            Ok(format!("d:{v}"))
        }
        fn float(&mut self, v: f64) -> Result<String, Self::Error> {
            Ok(format!("f:{v}"))
        }
        fn string(&mut self, v: &str) -> Result<String, Self::Error> {
            Ok(format!("{v:?}"))
        }
        fn begin_array(&mut self) -> Result<Vec<String>, Self::Error> {
            Ok(vec![])
        }
        fn array_item(&mut self, a: &mut Vec<String>, v: String) -> Result<(), Self::Error> {
            a.push(v);
            Ok(())
        }
        fn end_array(&mut self, a: Vec<String>) -> Result<String, Self::Error> {
            Ok(format!("[{}]", a.join(",")))
        }
        fn begin_object(&mut self) -> Result<Vec<String>, Self::Error> {
            Ok(vec![])
        }
        fn object_member(
            &mut self,
            o: &mut Vec<String>,
            k: Cow<'a, str>,
            v: String,
        ) -> Result<(), Self::Error> {
            o.push(format!("{k}={v}"));
            Ok(())
        }
        fn end_object(&mut self, o: Vec<String>) -> Result<String, Self::Error> {
            Ok(format!("{{{}}}", o.join(",")))
        }
    }

    fn read(text: &str, floats: bool) -> Result<String, ParseError> {
        match parse(text, ReadOptions { floats }, &mut Show) {
            Ok(v) => Ok(v),
            Err(Error::Parse(e)) => Err(e),
            Err(Error::Visitor(never)) => match never {},
        }
    }

    #[test]
    fn reads_every_kind_of_value() {
        assert_eq!(
            read(r#" {"a":[1,-0,12345678901234567890,1.50,2e3],"b":"x\u00e9\n","c":[true,false,null]} "#, false).unwrap(),
            r#"{a=[is:1,is:-0,ib:12345678901234567890,d:1.50,d:2000],b="xé\n",c=[true,false,null]}"#
        );
        assert_eq!(read("1.5", true).unwrap(), "f:1.5");
        assert_eq!(read("\u{feff}[]", false).unwrap(), "[]");
        assert_eq!(read(r#""\ud83d\ude00""#, false).unwrap(), "\"\u{1f600}\"");
    }

    #[test]
    fn refuses_what_is_not_json_with_the_offset() {
        let syntax = |text: &str| match read(text, false).unwrap_err() {
            ParseError::Syntax { what, offset } => (what, offset),
            other => panic!("{other:?}"),
        };
        assert_eq!(syntax(""), ("unexpected end", 0));
        assert_eq!(syntax("[1,]"), ("unexpected character", 3));
        assert_eq!(syntax("[1 2]"), ("expected ',' or ']'", 3));
        assert_eq!(syntax("NaN"), ("NaN and Infinity are not allowed", 0));
        assert_eq!(syntax("01"), ("extra data after the value", 1));
        assert_eq!(syntax(r#""\ud800""#), ("lone surrogate", 7));
        assert_eq!(syntax("1 2"), ("extra data after the value", 2));
        assert_eq!(syntax("1."), ("bad number", 2));
    }

    #[test]
    fn numbers_beyond_the_range_have_their_own_errors() {
        assert!(matches!(
            read("1e999", true).unwrap_err(),
            ParseError::FloatRange(_)
        ));
        assert!(matches!(
            read("79228162514264337593543950336.5", false).unwrap_err(),
            ParseError::DecimalOverflow(_)
        ));
    }

    #[test]
    fn nesting_is_limited() {
        let deep = |n: usize| format!("{}{}", "[".repeat(n), "]".repeat(n));
        assert!(read(&deep(MAX_DEPTH + 1), false).is_ok());
        assert!(matches!(
            read(&deep(MAX_DEPTH + 2), false).unwrap_err(),
            ParseError::Syntax {
                what: "structure too deep",
                ..
            }
        ));
    }

    fn read_stj(text: &str) -> Result<String, ParseError> {
        match parse_stj(text, ReadOptions::default(), &mut Show) {
            Ok(v) => Ok(v),
            Err(Error::Parse(e)) => Err(e),
            Err(Error::Visitor(never)) => match never {},
        }
    }

    #[test]
    fn the_stj_reader_has_the_limits_of_utf8_json_reader() {
        let deep = |n: usize| format!("{}{}", "[".repeat(n), "]".repeat(n));
        // 64 nested containers are accepted, the 65th is refused even when it is empty; a number inside the 64th is fine.
        assert!(read_stj(&deep(64)).is_ok());
        assert!(read_stj(&deep(65)).is_err());
        assert!(read_stj(&format!("{}0{}", "[".repeat(64), "]".repeat(64))).is_ok());
        // A byte order mark is not skipped.
        assert!(read_stj("\u{feff}[1]").is_err());
        assert!(read("\u{feff}[1]", false).is_ok());
    }

    #[test]
    fn the_stj_reader_rounds_a_decimal_as_get_decimal_does() {
        let one = |t: &str| read_stj(t).unwrap().strip_prefix("d:").unwrap().to_string();
        // 30 digits, the 29 first fit: the 30th decides, a tie goes up (decimal.Parse: to even).
        assert_eq!(
            one("467710019112.303954951988396445"),
            "467710019112.30395495198839645"
        );
        assert_eq!(
            read("467710019112.303954951988396445", false).unwrap(),
            "d:467710019112.30395495198839644"
        );
        // The 29th digit does not fit (above 2^96): a tie goes to the even digit, the others by the digit.
        assert_eq!(
            one("91616.364992292593790390433765"),
            "91616.36499229259379039043376"
        );
        assert_eq!(
            one("861958582349635684153559.31234792"),
            "861958582349635684153559.3123"
        );
        // Above a scale of 28 the digits are cut off and rounded to even, with every digit that goes.
        assert_eq!(
            one("6.805095294455165e-14"),
            "0.0000000000000680509529445516"
        );
        assert_eq!(one("5e-29"), "0.0000000000000000000000000000");
        assert_eq!(
            one("-0.4221545986148287353147726818513698"),
            "-0.4221545986148287353147726819"
        );
        // Beyond 96 bits.
        assert!(matches!(
            read_stj("1e29").unwrap_err(),
            ParseError::DecimalOverflow(_)
        ));
    }
}
