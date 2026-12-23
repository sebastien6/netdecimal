//! `loads`: JSON text to Python objects, keeping every number with a fraction or exponent as an exact `NetDecimal`.
use crate::NetDecimal;
use netdecimal_core::{Decimal, Error};
use pyo3::exceptions::{PyOverflowError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyBool, PyDict, PyFloat, PyInt, PyList, PyString};
use std::collections::HashMap;

const MAX_DEPTH: usize = 512;
const KEY_CACHE: usize = 1024;

pub struct Dec<'a, 'py> {
    py: Python<'py>,
    b: &'a [u8],
    i: usize,
    as_float: bool,
    keys: HashMap<&'a str, Bound<'py, PyString>>,
}

impl<'a, 'py> Dec<'a, 'py> {
    pub fn new(py: Python<'py>, text: &'a str, as_float: bool) -> Self {
        let b = text.as_bytes();
        let i = if b.starts_with(&[0xEF, 0xBB, 0xBF]) {
            3
        } else {
            0
        };
        Dec {
            py,
            b,
            i,
            as_float,
            keys: HashMap::new(),
        }
    }

    fn fail<T>(&self, what: &str) -> PyResult<T> {
        Err(PyValueError::new_err(format!(
            "invalid JSON: {what} at byte {}",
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

    pub fn document(&mut self) -> PyResult<Bound<'py, PyAny>> {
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

    fn value(&mut self, depth: usize) -> PyResult<Bound<'py, PyAny>> {
        if depth > MAX_DEPTH {
            return self.fail("structure too deep");
        }
        let py = self.py;
        match self.b.get(self.i) {
            None => self.fail("unexpected end"),
            Some(b'{') => self.object(depth),
            Some(b'[') => self.array(depth),
            Some(b'"') => Ok(self.string()?.into_any()),
            Some(b't') if self.literal(b"true") => Ok(PyBool::new(py, true).to_owned().into_any()),
            Some(b'f') if self.literal(b"false") => {
                Ok(PyBool::new(py, false).to_owned().into_any())
            }
            Some(b'n') if self.literal(b"null") => Ok(py.None().into_bound(py)),
            Some(b'-' | b'0'..=b'9') => self.number(),
            Some(b'N' | b'I') => self.fail("NaN and Infinity are not allowed"),
            Some(_) => self.fail("unexpected character"),
        }
    }

    fn object(&mut self, depth: usize) -> PyResult<Bound<'py, PyAny>> {
        let d = PyDict::new(self.py);
        self.i += 1;
        self.ws();
        if self.b.get(self.i) == Some(&b'}') {
            self.i += 1;
            return Ok(d.into_any());
        }
        loop {
            self.ws();
            if self.b.get(self.i) != Some(&b'"') {
                return self.fail("expected a string key");
            }
            let k = self.key()?;
            self.ws();
            if self.b.get(self.i) != Some(&b':') {
                return self.fail("expected ':'");
            }
            self.i += 1;
            self.ws();
            let v = self.value(depth + 1)?;
            d.set_item(k, v)?; // a repeated key keeps the last value, at the first position (as Newtonsoft)
            self.ws();
            match self.b.get(self.i) {
                Some(b',') => self.i += 1,
                Some(b'}') => {
                    self.i += 1;
                    return Ok(d.into_any());
                }
                _ => return self.fail("expected ',' or '}'"),
            }
        }
    }

    fn array(&mut self, depth: usize) -> PyResult<Bound<'py, PyAny>> {
        let mut items = Vec::new();
        self.i += 1;
        self.ws();
        if self.b.get(self.i) == Some(&b']') {
            self.i += 1;
            return Ok(PyList::empty(self.py).into_any());
        }
        loop {
            self.ws();
            items.push(self.value(depth + 1)?);
            self.ws();
            match self.b.get(self.i) {
                Some(b',') => self.i += 1,
                Some(b']') => {
                    self.i += 1;
                    return Ok(PyList::new(self.py, items)?.into_any());
                }
                _ => return self.fail("expected ',' or ']'"),
            }
        }
    }

    /// Reads a string (the cursor is on the opening quote); borrowed from the input when it has no escape.
    fn raw_string(&mut self) -> PyResult<std::borrow::Cow<'a, str>> {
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
                        .map_err(|_| PyValueError::new_err("invalid UTF-8"))?,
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

    fn hex4(&mut self) -> PyResult<u32> {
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

    fn string(&mut self) -> PyResult<Bound<'py, PyString>> {
        let s = self.raw_string()?;
        Ok(PyString::new(self.py, &s))
    }

    /// Object keys repeat from row to row, so the Python string of a key without escape is built once per call.
    fn key(&mut self) -> PyResult<Bound<'py, PyString>> {
        match self.raw_string()? {
            std::borrow::Cow::Borrowed(t) => {
                if let Some(k) = self.keys.get(t) {
                    return Ok(k.clone());
                }
                let k = PyString::new(self.py, t);
                if self.keys.len() < KEY_CACHE {
                    self.keys.insert(t, k.clone());
                }
                Ok(k)
            }
            std::borrow::Cow::Owned(s) => Ok(PyString::new(self.py, &s)),
        }
    }

    fn number(&mut self) -> PyResult<Bound<'py, PyAny>> {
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
            .map_err(|_| PyValueError::new_err("invalid UTF-8"))?;
        let py = self.py;
        if !frac {
            if text.len() <= 18 {
                let v: i64 = text
                    .parse()
                    .map_err(|_| PyValueError::new_err("bad integer"))?;
                return Ok(v.into_pyobject(py)?.into_any());
            }
            return py.get_type::<PyInt>().call1((text,));
        }
        if self.as_float {
            let v: f64 = text
                .parse()
                .map_err(|_| PyValueError::new_err("bad number"))?;
            if v.is_infinite() {
                return Err(PyOverflowError::new_err(format!(
                    "number {text} is out of the range of a float"
                )));
            }
            return Ok(PyFloat::new(py, v).into_any());
        }
        match text.parse::<Decimal>() {
            Ok(d) => Ok(Bound::new(py, NetDecimal(d))?.into_any()),
            Err(Error::Overflow) => Err(PyOverflowError::new_err(format!(
                "number {text} does not fit in a decimal (96 bits)"
            ))),
            Err(_) => Err(PyValueError::new_err(format!("bad number {text}"))),
        }
    }
}
