//! `loads`: JSON text to Python objects. The scanner is the core's; this file only builds the Python values.
use crate::NetDecimal;
use netdecimal_core::json::{parse, parse_stj, Error, ParseError, ReadOptions, Visitor};
use netdecimal_core::Decimal;
use pyo3::exceptions::{PyOverflowError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyBool, PyDict, PyFloat, PyInt, PyList, PyString};
use std::borrow::Cow;
use std::collections::HashMap;

const KEY_CACHE: usize = 1024;

/// Builds Python objects; object keys repeat from row to row, so the Python string of a key without escape is built once per call.
struct Builder<'a, 'py> {
    py: Python<'py>,
    keys: HashMap<&'a str, Bound<'py, PyString>>,
}

impl<'a, 'py> Visitor<'a> for Builder<'a, 'py> {
    type Value = Bound<'py, PyAny>;
    type Array = Vec<Bound<'py, PyAny>>;
    type Object = Bound<'py, PyDict>;
    type Error = PyErr;

    fn null(&mut self) -> PyResult<Self::Value> {
        Ok(self.py.None().into_bound(self.py))
    }

    fn boolean(&mut self, value: bool) -> PyResult<Self::Value> {
        Ok(PyBool::new(self.py, value).to_owned().into_any())
    }

    fn integer(&mut self, text: &'a str, small: Option<i64>) -> PyResult<Self::Value> {
        match small {
            Some(v) => Ok(v.into_pyobject(self.py)?.into_any()),
            // Python's own `int(text)`: it keeps Python's limit on the number of digits.
            None => self.py.get_type::<PyInt>().call1((text,)),
        }
    }

    fn decimal(&mut self, value: Decimal) -> PyResult<Self::Value> {
        Ok(Bound::new(self.py, NetDecimal(value))?.into_any())
    }

    fn float(&mut self, value: f64) -> PyResult<Self::Value> {
        Ok(PyFloat::new(self.py, value).into_any())
    }

    fn string(&mut self, value: &str) -> PyResult<Self::Value> {
        Ok(PyString::new(self.py, value).into_any())
    }

    fn begin_array(&mut self) -> PyResult<Self::Array> {
        Ok(Vec::new())
    }

    fn array_item(&mut self, array: &mut Self::Array, item: Self::Value) -> PyResult<()> {
        array.push(item);
        Ok(())
    }

    fn end_array(&mut self, array: Self::Array) -> PyResult<Self::Value> {
        if array.is_empty() {
            return Ok(PyList::empty(self.py).into_any());
        }
        Ok(PyList::new(self.py, array)?.into_any())
    }

    fn begin_object(&mut self) -> PyResult<Self::Object> {
        Ok(PyDict::new(self.py))
    }

    fn object_member(
        &mut self,
        object: &mut Self::Object,
        key: Cow<'a, str>,
        value: Self::Value,
    ) -> PyResult<()> {
        let k = match key {
            Cow::Borrowed(t) => {
                if let Some(k) = self.keys.get(t) {
                    k.clone()
                } else {
                    let k = PyString::new(self.py, t);
                    if self.keys.len() < KEY_CACHE {
                        self.keys.insert(t, k.clone());
                    }
                    k
                }
            }
            Cow::Owned(s) => PyString::new(self.py, &s),
        };
        // A repeated key keeps the last value, at the first position (as Newtonsoft).
        object.set_item(k, value)
    }

    fn end_object(&mut self, object: Self::Object) -> PyResult<Self::Value> {
        Ok(object.into_any())
    }
}

/// Reads `text` into Python objects.
pub fn loads<'py>(
    py: Python<'py>,
    text: &str,
    floats: bool,
    stj: bool,
) -> PyResult<Bound<'py, PyAny>> {
    let mut builder = Builder {
        py,
        keys: HashMap::new(),
    };
    let read = if stj { parse_stj } else { parse };
    match read(text, ReadOptions { floats }, &mut builder) {
        Ok(v) => Ok(v),
        Err(Error::Visitor(e)) => Err(e),
        Err(Error::Parse(e)) => Err(match e {
            ParseError::DecimalOverflow(_) | ParseError::FloatRange(_) => {
                PyOverflowError::new_err(e.to_string())
            }
            ParseError::Syntax { .. } | ParseError::BadNumber(_) => {
                PyValueError::new_err(e.to_string())
            }
        }),
    }
}
