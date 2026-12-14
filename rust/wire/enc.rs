//! `dumps`: a tree of Python objects to the JSON bytes Newtonsoft.Json writes (compact, UTF-8, no ASCII escaping).
use super::fmt::{write_datetime, write_f64, write_str};
use super::{Raw, UNKNOWN};
use crate::NetDecimal;
use pyo3::exceptions::{PyTypeError, PyValueError};
use pyo3::ffi;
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
    /// Escaped `"key":` text per key object (keys repeat from row to row). The key objects are alive for the whole call
    /// (the tree holds them and no Python code that could drop them runs), so an address identifies one string.
    keys: Vec<(usize, u32, u32)>,
    key_bytes: Vec<u8>,
    /// Number of calls into arbitrary Python code (`utcoffset`, `str` of an int subclass, `encode`); a dict is re-checked only then.
    calls: u32,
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
        let mut n: ffi::Py_ssize_t = 0;
        // SAFETY: `s` is a str; the buffer is its cached UTF-8 form, valid while `s` lives, and null for a lone surrogate.
        let p = unsafe { ffi::PyUnicode_AsUTF8AndSize(s.as_ptr(), &mut n) };
        if p.is_null() {
            unsafe { ffi::PyErr_Clear() };
            write_str(&mut self.out, &lossy(s)?);
        } else {
            let t = unsafe {
                std::str::from_utf8_unchecked(std::slice::from_raw_parts(
                    p.cast::<u8>(),
                    n as usize,
                ))
            };
            write_str(&mut self.out, t);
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
            self.calls += 1;
            self.out.extend_from_slice(o.str()?.to_str()?.as_bytes());
        }
        Ok(())
    }

    fn datetime(&mut self, d: &Bound<'_, PyDateTime>) -> PyResult<()> {
        self.calls += 1;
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

    pub fn new(date_only: bool) -> Self {
        Enc {
            out: Vec::with_capacity(1 << 16),
            date_only,
            keys: vec![(0, 0, 0); KEY_SLOTS],
            key_bytes: Vec::new(),
            calls: 0,
        }
    }

    /// A list or tuple, by borrowed item (no reference counting); a list that changes size during the call is an error.
    fn seq(&mut self, o: &Bound<'_, PyAny>, depth: usize, is_list: bool) -> PyResult<()> {
        let py = o.py();
        // SAFETY: `o` is a list or a tuple; the items are borrowed from it and used while the GIL is held.
        let len = unsafe {
            if is_list {
                ffi::PyList_Size(o.as_ptr())
            } else {
                ffi::PyTuple_Size(o.as_ptr())
            }
        };
        self.out.push(b'[');
        for i in 0..len {
            if i > 0 {
                self.out.push(b',');
            }
            let p = unsafe {
                if is_list {
                    ffi::PyList_GetItem(o.as_ptr(), i)
                } else {
                    ffi::PyTuple_GetItem(o.as_ptr(), i)
                }
            };
            if p.is_null() {
                return Err(PyErr::take(py)
                    .unwrap_or_else(|| PyValueError::new_err("list changed size during dumps")));
            }
            let item = unsafe { Borrowed::from_ptr(py, p) };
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
        // Exact builtin types first (the hot path, one pointer comparison each), then the rest and the subclasses.
        let p = o.as_ptr();
        // SAFETY: `p` is a live object; the type objects are static.
        let ty = unsafe { ffi::Py_TYPE(p) };
        unsafe {
            if ty == std::ptr::addr_of_mut!(ffi::PyUnicode_Type) {
                return self.string(o.cast_unchecked::<PyString>());
            }
            if ty == std::ptr::addr_of_mut!(ffi::PyLong_Type) {
                return self.int(o);
            }
            if ty == std::ptr::addr_of_mut!(ffi::PyDict_Type) {
                return self.dict(o.cast_unchecked::<PyDict>(), depth);
            }
            if ty == std::ptr::addr_of_mut!(ffi::PyFloat_Type) {
                write_f64(&mut self.out, ffi::PyFloat_AsDouble(p));
                return Ok(());
            }
            if p == ffi::Py_None() {
                self.out.extend_from_slice(b"null");
                return Ok(());
            }
            if ty == std::ptr::addr_of_mut!(ffi::PyBool_Type) {
                self.out.extend_from_slice(if p == ffi::Py_True() {
                    b"true"
                } else {
                    b"false"
                });
                return Ok(());
            }
            if ty == std::ptr::addr_of_mut!(ffi::PyList_Type) {
                return self.seq(o, depth, true);
            }
        }
        if let Ok(n) = o.cast_exact::<NetDecimal>() {
            let _ = write!(self.out, "{}", n.get().0);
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
        if o.cast::<PyList>().is_ok() {
            return self.seq(o, depth, true);
        }
        if o.cast::<PyTuple>().is_ok() {
            return self.seq(o, depth, false);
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
            write_f64(&mut self.out, o.extract::<f64>()?);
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
            let a = self.key_bytes.len();
            self.key_bytes.extend_from_slice(&self.out[start..]);
            self.keys[slot] = (id, a as u32, self.key_bytes.len() as u32);
        }
        Ok(())
    }

    fn dict(&mut self, d: &Bound<'_, PyDict>, depth: usize) -> PyResult<()> {
        let py = d.py();
        // SAFETY: PyDict_Next hands out borrowed references, valid while the dict is not resized; the size is checked each step.
        let size = unsafe { ffi::PyDict_Size(d.as_ptr()) };
        self.out.push(b'{');
        let mut pos: ffi::Py_ssize_t = 0;
        let (mut k, mut v): (*mut ffi::PyObject, *mut ffi::PyObject) =
            (std::ptr::null_mut(), std::ptr::null_mut());
        let mut first = true;
        let calls = self.calls;
        while unsafe { ffi::PyDict_Next(d.as_ptr(), &mut pos, &mut k, &mut v) } != 0 {
            if self.calls != calls && unsafe { ffi::PyDict_Size(d.as_ptr()) } != size {
                return Err(PyValueError::new_err("dict changed size during dumps"));
            }
            if !first {
                self.out.push(b',');
            }
            first = false;
            let (kb, vb) = unsafe { (Borrowed::from_ptr(py, k), Borrowed::from_ptr(py, v)) };
            self.key(&kb)?;
            self.value(&vb, depth + 1)?;
        }
        if self.calls != calls && unsafe { ffi::PyDict_Size(d.as_ptr()) } != size {
            return Err(PyValueError::new_err("dict changed size during dumps"));
        }
        self.out.push(b'}');
        Ok(())
    }
}
