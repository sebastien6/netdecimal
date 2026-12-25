//! `dumps`: a tree of Python objects to the JSON bytes Newtonsoft.Json writes (compact, UTF-8, no ASCII escaping).
use super::fmt::{write_datetime, write_decimal, write_f64, write_str};
use super::{Raw, UNKNOWN};
use crate::NetDecimal;
use pyo3::exceptions::{PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::PyAnyMethods;
use pyo3::types::{
    PyBool, PyBytes, PyDate, PyDateAccess, PyDateTime, PyDelta, PyDeltaAccess, PyDict, PyFloat,
    PyInt, PyList, PyString, PyTimeAccess, PyTuple,
};
use std::io::Write;
use std::sync::atomic::Ordering;

const MAX_DEPTH: usize = 512;
const KEY_SLOTS: usize = 512;

pub struct Enc {
    pub out: Vec<u8>,
    pub date_only: bool,
    /// Write doubles the way .NET Core 3.0 and 3.1 do (`dotnet=3`).
    pub core3: bool,
    /// Escaped `"key":` text per key object (keys repeat from row to row). Each cached key is kept alive in `held` for the
    /// whole call, so an address identifies one string.
    keys: Vec<(usize, u32, u32)>,
    key_bytes: Vec<u8>,
    held: Vec<Py<PyAny>>,
}

fn unknown(o: &Bound<'_, PyAny>, what: &str) -> PyErr {
    UNKNOWN.fetch_add(1, Ordering::Relaxed);
    let tn = o
        .get_type()
        .name()
        .map(|n| n.to_string())
        .unwrap_or_default();
    PyTypeError::new_err(format!("{what} of type {tn} is not JSON serializable"))
}

/// A `str` with lone surrogates: .NET holds UTF-16, so a valid pair is one character and a lone surrogate becomes U+FFFD.
fn lossy(s: &Bound<'_, PyString>) -> PyResult<String> {
    let b = s.call_method1("encode", ("utf-16-le", "surrogatepass"))?;
    let b = b.cast::<PyBytes>()?;
    let units: Vec<u16> = b
        .as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect();
    Ok(String::from_utf16_lossy(&units))
}

impl Enc {
    fn string(&mut self, s: &Bound<'_, PyString>) -> PyResult<()> {
        // `to_str` is the cached UTF-8 form; it fails only for a lone surrogate.
        match s.to_str() {
            Ok(t) => write_str(&mut self.out, t),
            Err(_) => write_str(&mut self.out, &lossy(s)?),
        }
        Ok(())
    }

    fn int(&mut self, o: &Bound<'_, PyAny>) -> PyResult<()> {
        if let Ok(v) = o.extract::<i64>() {
            self.out
                .extend_from_slice(itoa::Buffer::new().format(v).as_bytes());
        } else if let Ok(v) = o.extract::<u64>() {
            self.out
                .extend_from_slice(itoa::Buffer::new().format(v).as_bytes());
        } else {
            self.out.extend_from_slice(o.str()?.to_str()?.as_bytes());
        }
        Ok(())
    }

    fn datetime(&mut self, d: &Bound<'_, PyDateTime>) -> PyResult<()> {
        let offset = d.call_method0("utcoffset")?;
        let off = if offset.is_none() {
            None
        } else {
            let t = offset.cast::<PyDelta>()?;
            Some(t.get_days() * 1440 + t.get_seconds() / 60)
        };
        write_datetime(
            &mut self.out,
            d.get_year(),
            d.get_month().into(),
            d.get_day().into(),
            d.get_hour().into(),
            d.get_minute().into(),
            d.get_second().into(),
            d.get_microsecond(),
            off,
        );
        Ok(())
    }

    fn date(&mut self, d: &Bound<'_, PyDate>) {
        if self.date_only {
            let _ = write!(
                self.out,
                "\"{:04}-{:02}-{:02}\"",
                d.get_year(),
                d.get_month(),
                d.get_day()
            );
        } else {
            write_datetime(
                &mut self.out,
                d.get_year(),
                d.get_month().into(),
                d.get_day().into(),
                0,
                0,
                0,
                0,
                None,
            );
        }
    }

    pub fn new(date_only: bool, core3: bool) -> Self {
        Enc {
            out: Vec::with_capacity(1 << 16),
            date_only,
            core3,
            keys: vec![(0, 0, 0); KEY_SLOTS],
            key_bytes: Vec::new(),
            held: Vec::new(),
        }
    }

    fn seq_items<'py>(
        &mut self,
        items: impl Iterator<Item = Bound<'py, PyAny>>,
        depth: usize,
    ) -> PyResult<()> {
        self.out.push(b'[');
        for (i, item) in items.enumerate() {
            if i > 0 {
                self.out.push(b',');
            }
            self.value(&item, depth + 1)?;
        }
        self.out.push(b']');
        Ok(())
    }

    pub fn value(&mut self, o: &Bound<'_, PyAny>, depth: usize) -> PyResult<()> {
        if depth > MAX_DEPTH {
            return Err(PyValueError::new_err(
                "structure too deep, or circular reference",
            ));
        }
        // Exact builtin types first (the hot path), then the rest and the subclasses.
        if let Ok(t) = o.cast_exact::<PyString>() {
            return self.string(t);
        }
        if o.cast_exact::<PyInt>().is_ok() {
            return self.int(o);
        }
        if let Ok(d) = o.cast_exact::<PyDict>() {
            return self.dict(d, depth);
        }
        if let Ok(f) = o.cast_exact::<PyFloat>() {
            write_f64(&mut self.out, f.value(), self.core3);
            return Ok(());
        }
        if o.is_none() {
            self.out.extend_from_slice(b"null");
            return Ok(());
        }
        if let Ok(b) = o.cast_exact::<PyBool>() {
            self.out
                .extend_from_slice(if b.is_true() { b"true" } else { b"false" });
            return Ok(());
        }
        if let Ok(l) = o.cast_exact::<PyList>() {
            return self.seq_items(l.iter(), depth);
        }
        if let Ok(n) = o.cast_exact::<NetDecimal>() {
            let d = &n.get().0;
            write_decimal(&mut self.out, d.is_negative(), d.mantissa(), d.scale());
            return Ok(());
        }
        if let Ok(r) = o.cast_exact::<Raw>() {
            self.out.extend_from_slice(r.get().text.as_bytes());
            return Ok(());
        }
        if let Ok(d) = o.cast::<PyDateTime>() {
            return self.datetime(d);
        }
        if let Ok(d) = o.cast::<PyDate>() {
            self.date(d);
            return Ok(());
        }
        if let Ok(s) = o.cast::<PyString>() {
            return self.string(s);
        }
        if let Ok(d) = o.cast::<PyDict>() {
            return self.dict(d, depth);
        }
        if let Ok(l) = o.cast::<PyList>() {
            return self.seq_items(l.iter(), depth);
        }
        if let Ok(t) = o.cast::<PyTuple>() {
            return self.seq_items(t.iter(), depth);
        }
        if o.is_instance_of::<PyBool>() {
            self.out
                .extend_from_slice(if o.is_truthy()? { b"true" } else { b"false" });
            return Ok(());
        }
        if o.is_instance_of::<PyInt>() {
            return self.int(o);
        }
        if o.is_instance_of::<PyFloat>() {
            write_f64(&mut self.out, o.extract::<f64>()?, self.core3);
            return Ok(());
        }
        Err(unknown(o, "object"))
    }

    fn key(&mut self, k: &Bound<'_, PyAny>) -> PyResult<()> {
        let id = k.as_ptr() as usize;
        // Direct-mapped cache: a collision only costs a re-escape.
        let slot = ((id >> 4).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 55) & (KEY_SLOTS - 1);
        let (sid, a, b) = self.keys[slot];
        if sid == id {
            self.out
                .extend_from_slice(&self.key_bytes[a as usize..b as usize]);
            return Ok(());
        }
        let Ok(s) = k.cast::<PyString>() else {
            return Err(unknown(k, "dict key"));
        };
        let start = self.out.len();
        self.string(s)?;
        self.out.push(b':');
        if self.key_bytes.len() < (1 << 20) {
            self.held.push(k.clone().unbind());
            let a = self.key_bytes.len();
            self.key_bytes.extend_from_slice(&self.out[start..]);
            self.keys[slot] = (id, a as u32, self.key_bytes.len() as u32);
        }
        Ok(())
    }

    fn dict(&mut self, d: &Bound<'_, PyDict>, depth: usize) -> PyResult<()> {
        // Snapshots of the keys and of the values (two lists of references): Python code run while encoding cannot invalidate
        // the iteration, and nothing is allocated per item.
        let (keys, values) = (d.keys(), d.values());
        self.out.push(b'{');
        for (i, (k, v)) in keys.iter().zip(values.iter()).enumerate() {
            if i > 0 {
                self.out.push(b',');
            }
            self.key(&k)?;
            self.value(&v, depth + 1)?;
        }
        self.out.push(b'}');
        Ok(())
    }
}
