//! `netdecimal._rs` JSON functions: `dumps` writes what Newtonsoft.Json writes, `loads` reads numbers as exact decimals.
#![forbid(unsafe_code)]

mod dec;
mod enc;
mod fmt;

use pyo3::exceptions::{PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyString};
use std::sync::atomic::{AtomicU64, Ordering};

pub(crate) static UNKNOWN: AtomicU64 = AtomicU64::new(0);

/// JSON text already formatted, inserted as is by `dumps` (not checked: the caller owns its validity).
#[pyclass(frozen, module = "netdecimal._rs", name = "Raw")]
pub struct Raw {
    /// The text.
    #[pyo3(get)]
    pub text: String,
}

#[pymethods]
impl Raw {
    #[new]
    fn new(text: String) -> Self {
        Raw { text }
    }
    fn __repr__(&self) -> String {
        format!("Raw({:?})", self.text)
    }
    fn __str__(&self) -> String {
        self.text.clone()
    }
}

/// `dumps(tree, *, dates="datetime") -> bytes`: the JSON Newtonsoft.Json writes by default (compact, UTF-8, keys in insertion order).
///
/// Supported: dict (str keys), list, tuple, str, int (any size), bool, None, float, NetDecimal (exact text, scale kept),
/// datetime, date (`dates="datetime"`: midnight datetime; `"date"`: `YYYY-MM-DD`) and Raw. `dotnet` is the major version of the .NET
/// runtime to imitate (default 9): only 3 (.NET Core 3.0 and 3.1) writes some large doubles differently, with 16 or 17 digits. Any other type raises `TypeError`
/// and increments `unknown_type_count()`.
#[pyfunction]
#[pyo3(signature = (tree, *, dates = "datetime", dotnet = 9))]
fn dumps<'py>(
    py: Python<'py>,
    tree: &Bound<'py, PyAny>,
    dates: &str,
    dotnet: i64,
) -> PyResult<Bound<'py, PyBytes>> {
    crate::check_dotnet(dotnet)?;
    let date_only = match dates {
        "datetime" => false,
        "date" => true,
        _ => return Err(PyValueError::new_err("dates must be 'datetime' or 'date'")),
    };
    let mut e = enc::Enc::new(date_only, dotnet == 3);
    e.value(tree, 0)?;
    Ok(PyBytes::new(py, &e.out))
}

/// `loads(data, *, numbers="decimal")`: bytes or str to a tree. Integers become `int` (any size); numbers with a fraction or an
/// exponent become `NetDecimal` from the exact text (`numbers="float"`: `float`). `NaN` and `Infinity` are refused; a repeated key
/// keeps the last value. Raises `ValueError` (with the byte offset) on invalid JSON, `OverflowError` for a number beyond 96 bits.
#[pyfunction]
#[pyo3(signature = (data, *, numbers = "decimal"))]
fn loads<'py>(
    py: Python<'py>,
    data: &Bound<'py, PyAny>,
    numbers: &str,
) -> PyResult<Bound<'py, PyAny>> {
    let as_float = match numbers {
        "decimal" => false,
        "float" => true,
        _ => {
            return Err(PyValueError::new_err(
                "numbers must be 'decimal' or 'float'",
            ))
        }
    };
    let text: &str = if let Ok(b) = data.cast::<PyBytes>() {
        std::str::from_utf8(b.as_bytes()).map_err(|e| {
            PyValueError::new_err(format!("invalid UTF-8 at byte {}", e.valid_up_to()))
        })?
    } else if let Ok(s) = data.cast::<PyString>() {
        s.to_str()?
    } else {
        return Err(PyTypeError::new_err("loads() takes bytes or str"));
    };
    dec::Dec::new(py, text, as_float).document()
}

/// Number of values `dumps` refused because of their type, since the start (or the last reset).
#[pyfunction]
fn unknown_type_count() -> u64 {
    UNKNOWN.load(Ordering::Relaxed)
}

/// Sets `unknown_type_count()` back to zero.
#[pyfunction]
fn reset_unknown_type_count() {
    UNKNOWN.store(0, Ordering::Relaxed);
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<Raw>()?;
    m.add_function(wrap_pyfunction!(dumps, m)?)?;
    m.add_function(wrap_pyfunction!(loads, m)?)?;
    m.add_function(wrap_pyfunction!(unknown_type_count, m)?)?;
    m.add_function(wrap_pyfunction!(reset_unknown_type_count, m)?)?;
    Ok(())
}
