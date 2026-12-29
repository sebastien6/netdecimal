//! `dumps`: a tree of Python objects to the JSON bytes Newtonsoft.Json writes (compact, UTF-8, no ASCII escaping).
use super::{Raw, UNKNOWN};
use crate::NetDecimal;
use netdecimal_core::json::{
    key_to_text, key_to_text_stj, DateTime, StjOptions, WriteOptions, Writer, Zone, MAX_DEPTH,
};
use pyo3::exceptions::{PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::PyAnyMethods;
use pyo3::types::{
    PyBool, PyBytes, PyDate, PyDateAccess, PyDateTime, PyDelta, PyDeltaAccess, PyDict, PyFloat,
    PyInt, PyList, PyString, PyTimeAccess, PyTuple,
};
use std::sync::atomic::Ordering;

const KEY_SLOTS: usize = 512;

pub struct Enc {
    pub w: Writer,
    /// Escaped `"key":` text per key object (keys repeat from row to row). Each cached key is kept alive in `held` for the
    /// whole call, so an address identifies one string.
    keys: Vec<(usize, u32, u32)>,
    key_bytes: Vec<u8>,
    held: Vec<Py<PyAny>>,
    /// The `System.Text.Json` style (keys are escaped by its encoder).
    stj: bool,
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
            Ok(t) => self.w.string(t),
            Err(_) => self.w.string(&lossy(s)?),
        }
        Ok(())
    }

    fn int(&mut self, o: &Bound<'_, PyAny>) -> PyResult<()> {
        if let Ok(v) = o.extract::<i64>() {
            self.w.int(v);
        } else if let Ok(v) = o.extract::<u64>() {
            self.w.uint(v);
        } else {
            self.w.integer_text(o.str()?.to_str()?);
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
        let zone = match off {
            None => Zone::None,
            Some(0) => Zone::Utc,
            Some(m) => Zone::Offset(m),
        };
        self.w.datetime(&DateTime {
            year: d.get_year(),
            month: d.get_month().into(),
            day: d.get_day().into(),
            hour: d.get_hour().into(),
            minute: d.get_minute().into(),
            second: d.get_second().into(),
            // Python keeps microseconds, .NET counts 100 ns ticks.
            ticks: d.get_microsecond() * 10,
            zone,
        });
        Ok(())
    }

    fn date(&mut self, d: &Bound<'_, PyDate>) {
        self.w
            .date(d.get_year(), d.get_month().into(), d.get_day().into());
    }

    pub fn new(date_only: bool, core3: bool) -> Self {
        Self::with(
            Writer::new(WriteOptions { date_only, core3 }, 1 << 16),
            false,
        )
    }

    /// The writer of the `System.Text.Json` style.
    pub fn stj(options: StjOptions) -> Self {
        Self::with(Writer::stj(options, 1 << 16), true)
    }

    fn with(w: Writer, stj: bool) -> Self {
        Enc {
            w,
            keys: vec![(0, 0, 0); KEY_SLOTS],
            key_bytes: Vec::new(),
            held: Vec::new(),
            stj,
        }
    }

    fn seq_items<'py>(
        &mut self,
        items: impl Iterator<Item = Bound<'py, PyAny>>,
        depth: usize,
    ) -> PyResult<()> {
        self.w.begin_array();
        for item in items {
            self.value(&item, depth + 1)?;
        }
        self.w.end_array();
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
            self.w.float(f.value());
            return Ok(());
        }
        if o.is_none() {
            self.w.null();
            return Ok(());
        }
        if let Ok(b) = o.cast_exact::<PyBool>() {
            self.w.boolean(b.is_true());
            return Ok(());
        }
        if let Ok(l) = o.cast_exact::<PyList>() {
            return self.seq_items(l.iter(), depth);
        }
        if let Ok(n) = o.cast_exact::<NetDecimal>() {
            self.w.decimal(&n.get().0);
            return Ok(());
        }
        if let Ok(r) = o.cast_exact::<Raw>() {
            self.w.raw(&r.get().text);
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
            self.w.boolean(o.is_truthy()?);
            return Ok(());
        }
        if o.is_instance_of::<PyInt>() {
            return self.int(o);
        }
        if o.is_instance_of::<PyFloat>() {
            self.w.float(o.extract::<f64>()?);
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
            self.w.key_text(&self.key_bytes[a as usize..b as usize]);
            return Ok(());
        }
        let Ok(s) = k.cast::<PyString>() else {
            return Err(unknown(k, "dict key"));
        };
        let mut text = Vec::new();
        let to_text = if self.stj {
            key_to_text_stj
        } else {
            key_to_text
        };
        match s.to_str() {
            Ok(t) => to_text(t, &mut text),
            Err(_) => to_text(&lossy(s)?, &mut text),
        }
        self.w.key_text(&text);
        if self.key_bytes.len() < (1 << 20) {
            self.held.push(k.clone().unbind());
            let a = self.key_bytes.len();
            self.key_bytes.extend_from_slice(&text);
            self.keys[slot] = (id, a as u32, self.key_bytes.len() as u32);
        }
        Ok(())
    }

    fn dict(&mut self, d: &Bound<'_, PyDict>, depth: usize) -> PyResult<()> {
        // Snapshots of the keys and of the values (two lists of references): Python code run while encoding cannot invalidate
        // the iteration, and nothing is allocated per item.
        let (keys, values) = (d.keys(), d.values());
        self.w.begin_object();
        for (k, v) in keys.iter().zip(values.iter()) {
            self.key(&k)?;
            self.value(&v, depth + 1)?;
        }
        self.w.end_object();
        Ok(())
    }
}
