//! Python binding of `netdecimal-core`: the class `netdecimal._rs.NetDecimal`, with the same API as the pure-Python class in
//! `netdecimal._core`. All arithmetic lives in the core crate; this file only converts arguments and errors. The class is `frozen`
//! (immutable, no interior mutability), so it is safe to share between threads, including on a free-threaded Python.
//!
//! The doc comments of the methods become the Python docstrings.
#![forbid(unsafe_code)]
#![warn(missing_docs)]
use netdecimal_core::{Decimal, Error, MidpointRounding, NumberFormat, NumberStyles};
use pyo3::exceptions::{PyOverflowError, PyTypeError, PyValueError, PyZeroDivisionError};
use pyo3::prelude::*;
use pyo3::types::{PyBool, PyFloat, PyInt, PyString};
use std::cmp::Ordering;

mod wire;

/// Converts a core error into the matching Python exception (`OverflowError`, `ZeroDivisionError`, `ValueError`).
fn err(e: Error, text: &str) -> PyErr {
    match e {
        Error::Overflow => {
            PyOverflowError::new_err("Value was either too large or too small for a Decimal.")
        }
        Error::DivideByZero => PyZeroDivisionError::new_err("Attempted to divide by zero."),
        Error::Format => PyValueError::new_err(format!("not a valid decimal: {text:?}")),
        // `Error` is non-exhaustive; the core has no other failure today.
        other => PyValueError::new_err(other.to_string()),
    }
}
/// The `NumberStyles` flags and the culture of a `parse`: `ValueError` for flags a decimal cannot use, or a culture that is not in the table.
fn parse_settings(styles: i64, culture: &str) -> PyResult<(NumberStyles, &'static NumberFormat)> {
    let flags = u32::try_from(styles)
        .map(NumberStyles)
        .ok()
        .filter(|f| f.is_valid());
    let Some(flags) = flags else {
        return Err(PyValueError::new_err(
            "styles must be NumberStyles flags a decimal can use (not AllowHexSpecifier, no other bit)",
        ));
    };
    let Some(format) = NumberFormat::culture(culture) else {
        return Err(PyValueError::new_err(format!(
            "unknown culture {culture:?}: \"\" (invariant), en-US, en-GB, fr-FR, de-DE, es-ES, it-IT, pt-BR or ja-JP"
        )));
    };
    Ok((flags, format))
}
/// `dotnet` is a major version number.
fn check_dotnet(dotnet: i64) -> PyResult<()> {
    if dotnet < 1 {
        return Err(PyValueError::new_err(
            "dotnet is a major version number (4 for .NET Framework, 6, 8, 9, 10...)",
        ));
    }
    Ok(())
}
/// The `OverflowError` of a conversion to an integer type, worded as .NET words it.
fn too_big(target: &str) -> PyErr {
    PyOverflowError::new_err(format!(
        "Value was either too large or too small for {target}."
    ))
}
/// Wraps a core result as a `NetDecimal`, or raises the matching exception.
fn ok(r: netdecimal_core::Result) -> PyResult<NetDecimal> {
    r.map(NetDecimal).map_err(|e| err(e, ""))
}

/// Converts any accepted operand (`NetDecimal`, `int`, `str`, `decimal.Decimal`) to a core value; floats and bools raise `TypeError`.
fn to_d(o: &Bound<'_, PyAny>) -> PyResult<Decimal> {
    if let Ok(n) = o.cast::<NetDecimal>() {
        return Ok(n.get().0);
    }
    if o.is_instance_of::<PyBool>() || o.is_instance_of::<PyFloat>() {
        return Err(PyTypeError::new_err(
            "build a NetDecimal from text or an integer, never from a float",
        ));
    }
    if o.is_instance_of::<PyInt>() {
        return match o.extract::<i128>() {
            Ok(v) => Decimal::try_from(v).map_err(|e| err(e, "")),
            Err(_) => Err(PyOverflowError::new_err(
                "Value was either too large or too small for a Decimal.",
            )),
        };
    }
    if let Ok(s) = o.cast::<PyString>() {
        let t = s.to_str()?;
        return t.parse::<Decimal>().map_err(|e| err(e, t));
    }
    let tn = o.get_type().name()?.to_string();
    if tn == "Decimal" {
        let t = o.str()?.to_string();
        return t.parse::<Decimal>().map_err(|e| err(e, &t));
    }
    Err(PyTypeError::new_err(format!(
        "cannot build a NetDecimal from {tn}"
    )))
}

/// An immutable decimal with the arithmetic of .NET `System.Decimal`: a 96-bit magnitude and a scale from 0 to 28.
///
/// Results are fitted as .NET does: scale capped at 28, half-to-even rounding when digits are lost, `OverflowError` beyond 96 bits.
/// Build values from text or integers, never from floats.
///
/// Example: `NetDecimal("1.50") * 2` is `3.00`.
#[pyclass(frozen, module = "netdecimal._rs", name = "NetDecimal")]
#[derive(Clone, Copy)]
pub struct NetDecimal(pub(crate) Decimal);

#[pymethods]
#[allow(clippy::wrong_self_convention)] // `to_int32` and the others are the Python names of .NET's `ToInt32`, taken by reference
impl NetDecimal {
    /// Creates a value from text, an integer, a `decimal.Decimal` or another `NetDecimal` (no argument gives 0).
    #[new]
    #[pyo3(signature = (value=None))]
    fn new(value: Option<&Bound<'_, PyAny>>) -> PyResult<Self> {
        match value {
            None => Ok(NetDecimal(Decimal::ZERO)),
            Some(v) => Ok(NetDecimal(to_d(v)?)),
        }
    }
    /// The `(decimal)double` cast of .NET up to .NET 10: the float rounded to **15 significant digits** (half to even), digit for digit.
    ///
    /// `NetDecimal.from_double(0.1)` is `0.1` and `from_double(1 / 3)` is `0.333333333333333`; a float of 15 digits or more before the
    /// point gets zeros after them (`1234567890123456789.0` gives `1234567890123460000`). A magnitude below about 1e-28 gives zero.
    /// This is the one sanctioned way to turn a float into a `NetDecimal`; the constructor and the operators still refuse floats.
    /// An `int` is first converted to a float, as `(decimal)(double)i` does.
    ///
    /// `dotnet` is the major version of the .NET runtime to imitate (default 9, which also covers .NET Framework and every .NET Core and .NET version up to 10).
    /// From 11 on the cast is exact: `from_double(0.1, dotnet=11)` is `0.1000000000000000055511151231`.
    ///
    /// Raises `OverflowError` for `nan`, the infinities and a magnitude of 2**96 or more, and `TypeError` for anything but a float or int.
    #[staticmethod]
    #[pyo3(signature = (value, *, dotnet = 9))]
    fn from_double(value: &Bound<'_, PyAny>, dotnet: i64) -> PyResult<NetDecimal> {
        if dotnet < 1 {
            return Err(PyValueError::new_err(
                "dotnet is a major version number (4 for .NET Framework, 6, 8, 9, 10...)",
            ));
        }
        if value.is_instance_of::<PyBool>()
            || !(value.is_instance_of::<PyFloat>() || value.is_instance_of::<PyInt>())
        {
            let tn = value.get_type().name()?.to_string();
            return Err(PyTypeError::new_err(format!(
                "from_double needs a float or an int, not {tn}"
            )));
        }
        let x = value
            .extract::<f64>()
            .map_err(|_| err(Error::Overflow, ""))?;
        ok(if dotnet >= 11 {
            Decimal::from_f64_exact(x)
        } else {
            Decimal::from_f64(x)
        })
    }
    /// The `(decimal)float` cast of .NET up to .NET 10: the value as a 32-bit float, rounded to **7 significant digits** (half to even).
    ///
    /// `NetDecimal.from_single(0.1)` is `0.1` (a Python float is first narrowed to 32 bits, as `(float)x` does) and
    /// `from_single(16777216)` is `16777220`. `dotnet` is the major version of the .NET runtime to imitate (default 9): from 11 on the cast is
    /// exact, `from_single(0.1, dotnet=11)` is `0.100000001490116119384765625`.
    ///
    /// Raises `OverflowError` for `nan`, the infinities, a magnitude beyond the 32-bit float range or of 2**96 or more, and `TypeError` for
    /// anything but a float or int.
    #[staticmethod]
    #[pyo3(signature = (value, *, dotnet = 9))]
    #[allow(clippy::cast_possible_truncation)]
    fn from_single(value: &Bound<'_, PyAny>, dotnet: i64) -> PyResult<NetDecimal> {
        if dotnet < 1 {
            return Err(PyValueError::new_err(
                "dotnet is a major version number (4 for .NET Framework, 6, 8, 9, 10...)",
            ));
        }
        if value.is_instance_of::<PyBool>()
            || !(value.is_instance_of::<PyFloat>() || value.is_instance_of::<PyInt>())
        {
            let tn = value.get_type().name()?.to_string();
            return Err(PyTypeError::new_err(format!(
                "from_single needs a float or an int, not {tn}"
            )));
        }
        let x = value
            .extract::<f64>()
            .map_err(|_| err(Error::Overflow, ""))? as f32;
        ok(if dotnet >= 11 {
            Decimal::from_f32_exact(x)
        } else {
            Decimal::from_f32(x)
        })
    }
    /// Number of digits after the decimal point (0 to 28), as `decimal.GetBits` reports it.
    #[getter]
    fn scale(&self) -> u32 {
        self.0.scale()
    }
    /// `decimal.GetBits`: `(lo, mid, hi, flags)`, four signed 32-bit integers as .NET returns them.
    ///
    /// The first three are the low, middle and high 32 bits of the magnitude; `flags` holds the scale in bits 16 to 23 and the sign in
    /// bit 31, so it is negative for a negative value. `NetDecimal("-1.50").get_bits()` is `(150, 0, 0, -2147352576)`.
    fn get_bits(&self) -> (i32, i32, i32, i32) {
        let b = self.0.to_bits();
        (b[0], b[1], b[2], b[3])
    }
    /// `new decimal(int[])`: the inverse of `get_bits`, from a list or tuple of four integers in the range of a signed 32-bit integer.
    ///
    /// The scale is kept as given: `from_bits((150, 0, 0, 2 << 16))` is `1.50`. Raises `ValueError` for flags that are not valid (a bit set
    /// other than the scale in bits 16 to 23 and the sign in bit 31, or a scale above 28) or for a length other than four, and
    /// `OverflowError` for an integer outside the signed 32-bit range. A negative zero loses its sign: this type has none.
    #[staticmethod]
    fn from_bits(bits: &Bound<'_, PyAny>) -> PyResult<NetDecimal> {
        if !(bits.is_instance_of::<pyo3::types::PyList>()
            || bits.is_instance_of::<pyo3::types::PyTuple>())
        {
            let tn = bits.get_type().name()?.to_string();
            return Err(PyTypeError::new_err(format!(
                "from_bits needs a list or a tuple of four integers, not {tn}"
            )));
        }
        let words: Vec<i32> = bits.extract()?;
        let words: [i32; 4] = words
            .try_into()
            .map_err(|_| PyValueError::new_err("bits must hold four integers"))?;
        ok(Decimal::from_bits(words))
    }
    /// `decimal.TryParse(text, styles, provider, out d)`: `None` where .NET returns false (not a number in those styles, or a value that does not fit).
    /// `styles` are the flags of `NumberStyles` (default `Number`: white space and one sign around the digits, a point and group separators; no exponent,
    /// currency or parentheses) and `culture` the name of a culture of the table (default `""`, the invariant culture; see `NumberStyles` and
    /// the README). `dotnet` is the major .NET version to imitate (default 9, which covers .NET Core 3.1 to 10; from 11 a space, U+00A0 and U+202F match each
    /// other as separators). The constructor is more lenient (it reads an exponent). Raises `TypeError` when `text` is not a str, `ValueError` for styles that
    /// a decimal cannot use (as .NET throws `ArgumentException`) or a culture that is not in the table.
    #[staticmethod]
    #[pyo3(signature = (text, styles = 111, culture = "", *, dotnet = 9))]
    fn try_parse(
        text: &Bound<'_, PyAny>,
        styles: i64,
        culture: &str,
        dotnet: i64,
    ) -> PyResult<Option<NetDecimal>> {
        check_dotnet(dotnet)?;
        let Ok(text) = text.cast::<pyo3::types::PyString>() else {
            let tn = text.get_type().name()?.to_string();
            return Err(PyTypeError::new_err(format!(
                "try_parse needs a str, not {tn}"
            )));
        };
        let (styles, format) = parse_settings(styles, culture)?;
        // A lone surrogate cannot be UTF-8; it is not a number either.
        let Ok(text) = text.to_str() else {
            return Ok(None);
        };
        Ok(
            Decimal::try_parse_styles(text, styles, format, dotnet as u32)
                .map_err(|e| err(e, text))?
                .map(NetDecimal),
        )
    }
    /// `decimal.Parse(text, styles, provider)`: like `try_parse`, but raises `ValueError` for a text that is not a number in those styles and
    /// `OverflowError` for a value that does not fit in 96 bits.
    #[staticmethod]
    #[pyo3(signature = (text, styles = 111, culture = "", *, dotnet = 9))]
    fn parse(
        text: &Bound<'_, PyAny>,
        styles: i64,
        culture: &str,
        dotnet: i64,
    ) -> PyResult<NetDecimal> {
        check_dotnet(dotnet)?;
        let Ok(text) = text.cast::<pyo3::types::PyString>() else {
            let tn = text.get_type().name()?.to_string();
            return Err(PyTypeError::new_err(format!("parse needs a str, not {tn}")));
        };
        let (styles, format) = parse_settings(styles, culture)?;
        let s = text
            .to_str()
            .map_err(|_| PyValueError::new_err("not a valid decimal: a lone surrogate"))?;
        Decimal::parse_styles(s, styles, format, dotnet as u32)
            .map(NetDecimal)
            .map_err(|e| err(e, s))
    }
    /// `new decimal(lo, mid, hi, isNegative, scale)`: the magnitude as three signed 32-bit integers (`-1` is `0xFFFFFFFF`), the sign and
    /// the scale. Raises `ValueError` when `scale` is not from 0 to 28, `OverflowError` for an integer outside the signed 32-bit range.
    /// A zero never keeps a sign here, so `from_parts(0, 0, 0, True, 2)` is `0.00`.
    #[staticmethod]
    fn from_parts(
        lo: i32,
        mid: i32,
        hi: i32,
        is_negative: bool,
        scale: i64,
    ) -> PyResult<NetDecimal> {
        if !(0..=i64::from(Decimal::MAX_SCALE)).contains(&scale) {
            return Err(PyValueError::new_err("Scale must be between 0 and 28."));
        }
        let m = u128::from(lo as u32) | u128::from(mid as u32) << 32 | u128::from(hi as u32) << 64;
        ok(Decimal::from_parts(is_negative, m, scale as u32))
    }
    /// Returns the value as a Python `decimal.Decimal` (the scale is kept).
    #[allow(clippy::wrong_self_convention)]
    fn to_decimal<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        py.import("decimal")?
            .getattr("Decimal")?
            .call1((self.0.to_string(),))
    }
    /// Text in invariant culture with all its decimals; a zero has no sign.
    /// `decimal.ToString(format, provider)`: a standard format (`"N2"`, `"C"`, `"P1"`, `"E3"`, `"F0"`, `"G"`, `"R"`) or a custom one
    /// (`"#,##0.00"`, `"0.0%"`), with the symbols of `culture` (a name of the table; the invariant culture by default).
    ///
    /// Raises `ValueError` for a format .NET refuses (`"D"`, `"X"`), for a precision above 1,000,000 digits and for a culture that
    /// is not in the table.
    #[pyo3(signature = (format = "G", culture = "", *, dotnet = 9))]
    fn to_string(&self, format: &str, culture: &str, dotnet: i64) -> PyResult<String> {
        check_dotnet(dotnet)?;
        let Some(f) = NumberFormat::culture(culture) else {
            return Err(PyValueError::new_err(format!(
                "unknown culture {culture:?}: \"\" (invariant), en-US, en-GB, fr-FR, de-DE, es-ES, it-IT, pt-BR or ja-JP"
            )));
        };
        self.0
            .format(format, f, dotnet as u32)
            .map_err(|e| match e {
                Error::Range => {
                    PyValueError::new_err("the precision of a format is at most 1,000,000 digits")
                }
                _ => PyValueError::new_err(format!("bad format string {format:?}")),
            })
    }
    fn __str__(&self) -> String {
        self.0.to_string()
    }
    /// `NetDecimal('1.50')`.
    fn __repr__(&self) -> String {
        format!("NetDecimal('{}')", self.0)
    }
    /// Hash equal to the hash of the equal `decimal.Decimal` or `int`.
    fn __hash__(&self, py: Python<'_>) -> PyResult<isize> {
        self.to_decimal(py)?.hash()
    }
    /// `False` only for zero.
    fn __bool__(&self) -> bool {
        !self.0.is_zero()
    }
    /// Pickle and copy support (rebuilds the value from its text).
    fn __reduce__<'py>(&self, py: Python<'py>) -> PyResult<(Bound<'py, PyAny>, (String,))> {
        Ok((
            py.get_type::<NetDecimal>().into_any(),
            (self.0.to_string(),),
        ))
    }
    /// Unary minus (zero stays zero).
    fn __neg__(&self) -> NetDecimal {
        NetDecimal(-self.0)
    }
    /// Unary plus.
    fn __pos__(&self) -> NetDecimal {
        *self
    }
    /// Absolute value.
    fn __abs__(&self) -> NetDecimal {
        NetDecimal(if self.0.is_negative() {
            -self.0
        } else {
            self.0
        })
    }
    /// `self + other`; the scale is the larger of the two. Raises `OverflowError` when 96 bits are not enough.
    fn __add__(&self, o: &Bound<'_, PyAny>) -> PyResult<NetDecimal> {
        ok(self.0.try_add(&to_d(o)?))
    }
    /// `other + self`.
    fn __radd__(&self, o: &Bound<'_, PyAny>) -> PyResult<NetDecimal> {
        ok(to_d(o)?.try_add(&self.0))
    }
    /// `self - other`; the scale is the larger of the two. Raises `OverflowError` when 96 bits are not enough.
    fn __sub__(&self, o: &Bound<'_, PyAny>) -> PyResult<NetDecimal> {
        ok(self.0.try_sub(&to_d(o)?))
    }
    /// `other - self`.
    fn __rsub__(&self, o: &Bound<'_, PyAny>) -> PyResult<NetDecimal> {
        ok(to_d(o)?.try_sub(&self.0))
    }
    /// `self * other`; the scales add up and are capped at 28 (half to even). Raises `OverflowError` when 96 bits are not enough.
    fn __mul__(&self, o: &Bound<'_, PyAny>) -> PyResult<NetDecimal> {
        ok(self.0.try_mul(&to_d(o)?))
    }
    /// `other * self`.
    fn __rmul__(&self, o: &Bound<'_, PyAny>) -> PyResult<NetDecimal> {
        ok(to_d(o)?.try_mul(&self.0))
    }
    /// `self / other` to 28 digits, trailing zeros removed as .NET does. Raises `ZeroDivisionError` for a zero divisor.
    fn __truediv__(&self, o: &Bound<'_, PyAny>) -> PyResult<NetDecimal> {
        ok(self.0.try_div(&to_d(o)?))
    }
    /// `other / self`.
    fn __rtruediv__(&self, o: &Bound<'_, PyAny>) -> PyResult<NetDecimal> {
        ok(to_d(o)?.try_div(&self.0))
    }
    /// Remainder with the sign of `self`. Raises `ZeroDivisionError` for a zero divisor.
    fn __mod__(&self, o: &Bound<'_, PyAny>) -> PyResult<NetDecimal> {
        ok(self.0.try_rem(&to_d(o)?))
    }
    /// `other % self`.
    fn __rmod__(&self, o: &Bound<'_, PyAny>) -> PyResult<NetDecimal> {
        ok(to_d(o)?.try_rem(&self.0))
    }
    /// Comparison by value (scale and the sign of zero are ignored); `NotImplemented` for an unsupported operand.
    fn __richcmp__(
        &self,
        py: Python<'_>,
        o: &Bound<'_, PyAny>,
        op: pyo3::basic::CompareOp,
    ) -> PyResult<Py<PyAny>> {
        use pyo3::basic::CompareOp::*;
        let other = match to_d(o) {
            Ok(d) => d,
            Err(_) => return Ok(py.NotImplemented()),
        };
        let c = self.0.compare(&other);
        let r = match op {
            Eq => c == Ordering::Equal,
            Ne => c != Ordering::Equal,
            Lt => c == Ordering::Less,
            Le => c != Ordering::Greater,
            Gt => c == Ordering::Greater,
            Ge => c != Ordering::Less,
        };
        Ok(PyBool::new(py, r).to_owned().into_any().unbind())
    }
    /// `Math.Round(value, decimals, mode)`: `decimals` from 0 to 28, `mode` a `MidpointRounding` (half to even by default).
    /// No digit is added when `decimals` is at least the scale.
    #[pyo3(signature = (decimals=0, mode=None))]
    fn round(&self, decimals: i64, mode: Option<&Bound<'_, PyAny>>) -> PyResult<NetDecimal> {
        if !(0..=28).contains(&decimals) {
            return Err(PyValueError::new_err("decimals must be between 0 and 28"));
        }
        let mode = match mode {
            None => MidpointRounding::ToEven,
            Some(m) => {
                let v: String = m.getattr("value")?.extract()?;
                match v.as_str() {
                    "away" => MidpointRounding::AwayFromZero,
                    "zero" => MidpointRounding::ToZero,
                    "down" => MidpointRounding::ToNegativeInfinity,
                    "up" => MidpointRounding::ToPositiveInfinity,
                    _ => MidpointRounding::ToEven,
                }
            }
        };
        Ok(NetDecimal(self.0.round(decimals as u32, mode)))
    }
    /// `Math.Truncate`: the integral part, scale 0.
    fn truncate(&self) -> NetDecimal {
        NetDecimal(self.0.trunc())
    }
    /// `Math.Floor`: the largest integer not above the value, scale 0.
    fn floor(&self) -> NetDecimal {
        NetDecimal(self.0.floor())
    }
    /// `Math.Ceiling`: the smallest integer not below the value, scale 0.
    fn ceiling(&self) -> NetDecimal {
        NetDecimal(self.0.ceil())
    }

    /// `Math.Sign`: -1, 0 or 1.
    fn sign(&self) -> i32 {
        self.0.sign()
    }
    /// `decimal.IsInteger`: no fractional part (`1.00` is an integer).
    fn is_integer(&self) -> bool {
        self.0.is_integer()
    }
    /// `decimal.IsNegative`: below zero. Zero has no sign here (.NET says `True` for its `-0m`).
    fn is_negative(&self) -> bool {
        self.0.is_negative()
    }
    /// `decimal.IsPositive`: zero or above (as .NET, `True` for zero).
    fn is_positive(&self) -> bool {
        self.0.is_positive()
    }
    /// `decimal.IsEvenInteger`: an integer divisible by 2; zero is even.
    fn is_even_integer(&self) -> bool {
        self.0.is_even_integer()
    }
    /// `decimal.IsOddInteger`: an integer that is not divisible by 2.
    fn is_odd_integer(&self) -> bool {
        self.0.is_odd_integer()
    }
    /// `decimal.IsCanonical`: `True` at scale 0 and when the last digit is not 0 (`1.0` and `0.00` are not canonical).
    fn is_canonical(&self) -> bool {
        self.0.is_canonical()
    }
    /// `Math.Min`: the smaller value (the second operand when they are equal).
    #[staticmethod]
    fn min(a: &Bound<'_, PyAny>, b: &Bound<'_, PyAny>) -> PyResult<NetDecimal> {
        Ok(NetDecimal(to_d(a)?.min(&to_d(b)?)))
    }
    /// `Math.Max`: the larger value (the first operand when they are equal).
    #[staticmethod]
    fn max(a: &Bound<'_, PyAny>, b: &Bound<'_, PyAny>) -> PyResult<NetDecimal> {
        Ok(NetDecimal(to_d(a)?.max(&to_d(b)?)))
    }
    /// `decimal.MinMagnitude`: the value closer to zero.
    #[staticmethod]
    fn min_magnitude(a: &Bound<'_, PyAny>, b: &Bound<'_, PyAny>) -> PyResult<NetDecimal> {
        Ok(NetDecimal(to_d(a)?.min_magnitude(&to_d(b)?)))
    }
    /// `decimal.MaxMagnitude`: the value farther from zero.
    #[staticmethod]
    fn max_magnitude(a: &Bound<'_, PyAny>, b: &Bound<'_, PyAny>) -> PyResult<NetDecimal> {
        Ok(NetDecimal(to_d(a)?.max_magnitude(&to_d(b)?)))
    }
    /// `Math.Clamp`: the value limited to `low..=high`. Raises `ValueError` when `low` is above `high`.
    fn clamp(&self, low: &Bound<'_, PyAny>, high: &Bound<'_, PyAny>) -> PyResult<NetDecimal> {
        ok(self.0.clamp(&to_d(low)?, &to_d(high)?))
    }
    /// `decimal.CopySign`: the magnitude of this value with the sign of `sign` (a zero counts as positive).
    fn copy_sign(&self, sign: &Bound<'_, PyAny>) -> PyResult<NetDecimal> {
        Ok(NetDecimal(self.0.copy_sign(&to_d(sign)?)))
    }

    /// `decimal.ToByte`: the value truncated towards zero. Raises `OverflowError` outside 0 to 255.
    fn to_byte(&self) -> PyResult<u8> {
        self.0.to_u8().map_err(|_| too_big("an unsigned byte"))
    }
    /// `decimal.ToSByte`: the value truncated towards zero. Raises `OverflowError` outside -128 to 127.
    fn to_sbyte(&self) -> PyResult<i8> {
        self.0.to_i8().map_err(|_| too_big("a signed byte"))
    }
    /// `decimal.ToInt16`: the value truncated towards zero. Raises `OverflowError` outside the range of a 16-bit integer.
    fn to_int16(&self) -> PyResult<i16> {
        self.0.to_i16().map_err(|_| too_big("an Int16"))
    }
    /// `decimal.ToUInt16`: the value truncated towards zero. Raises `OverflowError` outside 0 to 65535.
    fn to_uint16(&self) -> PyResult<u16> {
        self.0.to_u16().map_err(|_| too_big("a UInt16"))
    }
    /// `decimal.ToInt32`: the value truncated towards zero. Raises `OverflowError` outside the range of a 32-bit integer.
    fn to_int32(&self) -> PyResult<i32> {
        self.0.to_i32().map_err(|_| too_big("an Int32"))
    }
    /// `decimal.ToUInt32`: the value truncated towards zero. Raises `OverflowError` outside 0 to 4294967295.
    fn to_uint32(&self) -> PyResult<u32> {
        self.0.to_u32().map_err(|_| too_big("a UInt32"))
    }
    /// `decimal.ToInt64`: the value truncated towards zero. Raises `OverflowError` outside the range of a 64-bit integer.
    fn to_int64(&self) -> PyResult<i64> {
        self.0.to_i64().map_err(|_| too_big("an Int64"))
    }
    /// `decimal.ToUInt64`: the value truncated towards zero. Raises `OverflowError` outside 0 to 2**64 - 1.
    fn to_uint64(&self) -> PyResult<u64> {
        self.0.to_u64().map_err(|_| too_big("a UInt64"))
    }
    /// `decimal.ToDouble`. `dotnet` is the major .NET version to imitate (default 9, which covers .NET Core 3.1 to 10): the value is
    /// `(low 64 bits + high 32 bits * 2**64) / 10**scale` computed in double, as .NET does, so it is not always the nearest double.
    /// From 11 on `ToDouble` returns the nearest double.
    #[pyo3(signature = (*, dotnet = 9))]
    fn to_double(&self, dotnet: i64) -> PyResult<f64> {
        check_dotnet(dotnet)?;
        Ok(if dotnet >= 11 {
            self.0.to_f64_exact()
        } else {
            self.0.to_f64()
        })
    }
    /// `decimal.ToSingle`: `to_double` narrowed to 32 bits (two roundings), or from `dotnet=11` the nearest float32 (one rounding), returned as the float it is.
    #[pyo3(signature = (*, dotnet = 9))]
    fn to_single(&self, dotnet: i64) -> PyResult<f64> {
        check_dotnet(dotnet)?;
        Ok(f64::from(if dotnet >= 11 {
            self.0.to_f32_exact()
        } else {
            self.0.to_f32()
        }))
    }
    /// The integral part as a Python `int` (truncated towards zero, no limit but the 96 bits of the value). `int(d)`.
    fn __int__(&self) -> i128 {
        self.0.trunc_i128()
    }
    /// `to_double`. `float(d)`.
    fn __float__(&self) -> f64 {
        self.0.to_f64()
    }
}

/// Sum of a sequence, added left to right with every partial sum fitted as .NET does (`Enumerable.Sum`): one call instead of one per item.
///
/// An empty sequence gives 0. Items are converted like any operand (`NetDecimal`, `int`, `str`, `decimal.Decimal`).
#[pyfunction]
fn total(values: &Bound<'_, PyAny>) -> PyResult<NetDecimal> {
    let mut acc = Decimal::ZERO;
    for item in values.try_iter()? {
        acc = acc.try_add(&to_d(&item?)?).map_err(|e| err(e, ""))?;
    }
    Ok(NetDecimal(acc))
}

/// Average of a sequence: the sum divided by the number of items (`Enumerable.Average`). Raises `ValueError` for an empty sequence.
#[pyfunction]
fn mean(values: &Bound<'_, PyAny>) -> PyResult<NetDecimal> {
    let mut acc = Decimal::ZERO;
    let mut n: i128 = 0;
    for item in values.try_iter()? {
        acc = acc.try_add(&to_d(&item?)?).map_err(|e| err(e, ""))?;
        n += 1;
    }
    if n == 0 {
        return Err(PyValueError::new_err("sequence contains no elements"));
    }
    let count = Decimal::try_from(n).map_err(|e| err(e, ""))?;
    ok(acc.try_div(&count))
}

/// Dot product of two sequences of the same length: the products, each fitted, added left to right.
///
/// Raises `ValueError` when the lengths differ.
#[pyfunction]
fn dot(xs: &Bound<'_, PyAny>, ys: &Bound<'_, PyAny>) -> PyResult<NetDecimal> {
    let mut acc = Decimal::ZERO;
    let mut it_y = ys.try_iter()?;
    for x in xs.try_iter()? {
        let y = it_y
            .next()
            .ok_or_else(|| PyValueError::new_err("sequences have different lengths"))?;
        let p = to_d(&x?)?.try_mul(&to_d(&y?)?).map_err(|e| err(e, ""))?;
        acc = acc.try_add(&p).map_err(|e| err(e, ""))?;
    }
    if it_y.next().is_some() {
        return Err(PyValueError::new_err("sequences have different lengths"));
    }
    Ok(NetDecimal(acc))
}

/// The extension module `netdecimal._rs`.
#[pymodule]
fn _rs(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<NetDecimal>()?;
    m.add_function(wrap_pyfunction!(total, m)?)?;
    m.add_function(wrap_pyfunction!(mean, m)?)?;
    m.add_function(wrap_pyfunction!(dot, m)?)?;
    wire::register(m)?;
    Ok(())
}
