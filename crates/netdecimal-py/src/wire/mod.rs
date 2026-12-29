//! `netdecimal._rs` JSON functions: `dumps` writes what Newtonsoft.Json writes, `loads` reads numbers as exact decimals.
#![forbid(unsafe_code)]

mod dec;
mod enc;

use netdecimal_core::json::StjOptions;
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

/// `dumps(tree, *, dates="datetime", dotnet=9, style="newtonsoft", numbers_as_strings=False) -> bytes`: the JSON Newtonsoft.Json writes by
/// default (compact, UTF-8, keys in insertion order); with `style="stj"` the JSON `System.Text.Json` writes with its default encoder
/// (ASCII only: every other character is `\uXXXX`), `numbers_as_strings=True` being `JsonNumberHandling.WriteAsString`. In that style a value
/// .NET refuses (NaN, an infinity, an integer of more than 64 bits, more than 63 levels of nesting) raises `ValueError`.
///
/// Supported: dict (str keys), list, tuple, str, int (any size), bool, None, float, NetDecimal (exact text, scale kept),
/// datetime, date (`dates="datetime"`: midnight datetime; `"date"`: `YYYY-MM-DD`) and Raw. `dotnet` is the major version of the .NET
/// runtime to imitate (default 9): only 3 (.NET Core 3.0 and 3.1) writes some large doubles differently, with 16 or 17 digits. Any other type raises `TypeError`
/// and increments `unknown_type_count()`.
#[pyfunction]
#[pyo3(signature = (tree, *, dates = "datetime", dotnet = 9, style = "newtonsoft", numbers_as_strings = false))]
fn dumps<'py>(
    py: Python<'py>,
    tree: &Bound<'py, PyAny>,
    dates: &str,
    dotnet: i64,
    style: &str,
    numbers_as_strings: bool,
) -> PyResult<Bound<'py, PyBytes>> {
    crate::check_dotnet(dotnet)?;
    let date_only = match dates {
        "datetime" => false,
        "date" => true,
        _ => return Err(PyValueError::new_err("dates must be 'datetime' or 'date'")),
    };
    match style {
        "newtonsoft" => {
            if numbers_as_strings {
                return Err(PyValueError::new_err(
                    "numbers_as_strings needs style='stj'",
                ));
            }
            let mut e = enc::Enc::new(date_only, dotnet == 3);
            e.value(tree, 0)?;
            Ok(PyBytes::new(py, e.w.bytes()))
        }
        "stj" => {
            let mut e = enc::Enc::stj(StjOptions {
                date_only,
                core3: dotnet == 3,
                numbers_as_strings,
            });
            e.value(tree, 0)?;
            match e.w.finish() {
                Ok(bytes) => Ok(PyBytes::new(py, &bytes)),
                Err(why) => Err(PyValueError::new_err(why.to_string())),
            }
        }
        _ => Err(PyValueError::new_err("style must be 'newtonsoft' or 'stj'")),
    }
}

/// `loads(data, *, numbers="decimal", style="newtonsoft")`: bytes or str to a tree. Integers become `int` (any size); numbers with a fraction or an
/// exponent become `NetDecimal` from the exact text (`numbers="float"`: `float`). `NaN` and `Infinity` are refused; a repeated key
/// keeps the last value. `style="stj"` reads as `Utf8JsonReader` does (no byte order mark, at most 64 levels, a lone surrogate escape refused, a decimal rounded as `GetDecimal` does). Raises `ValueError` (with the byte offset) on invalid JSON, `OverflowError` for a number beyond 96 bits.
#[pyfunction]
#[pyo3(signature = (data, *, numbers = "decimal", style = "newtonsoft"))]
fn loads<'py>(
    py: Python<'py>,
    data: &Bound<'py, PyAny>,
    numbers: &str,
    style: &str,
) -> PyResult<Bound<'py, PyAny>> {
    let stj = match style {
        "newtonsoft" => false,
        "stj" => true,
        _ => return Err(PyValueError::new_err("style must be 'newtonsoft' or 'stj'")),
    };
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
    dec::loads(py, text, as_float, stj)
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
