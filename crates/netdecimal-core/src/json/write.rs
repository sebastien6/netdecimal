//! The JSON writer: every byte that `dumps` produces is decided here. A binding walks its own objects and calls the methods below in
//! document order; it never writes a comma, a quote or a digit itself.

use super::fmt::{
    non_finite_name, write_datetime_ticks, write_decimal, write_decimal_stj, write_f32_stj,
    write_f64, write_f64_stj, write_str, write_str_stj, Zone,
};
use crate::Decimal;
use std::io::Write;

/// Options of the [`Writer`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WriteOptions {
    /// A date without a time is written as `"yyyy-MM-dd"` (a `DateOnly`) instead of a datetime at midnight.
    pub date_only: bool,
    /// Doubles are written as .NET Core 3.0 and 3.1 do: a few large ones come out with 16 or 17 digits where every later version
    /// writes the shortest text.
    pub core3: bool,
}

/// Options of the writer that imitates `System.Text.Json` (`JsonSerializer.Serialize` of an object graph, compact, the default encoder).
///
/// Measured against real .NET Core 3.1 to 11: see `results/stj` of the netdecimal-bench repository. Not imitated yet: the relaxed encoder
/// (`UnsafeRelaxedJsonEscaping`, whose table of safe characters follows the Unicode version of each runtime) and indentation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StjOptions {
    /// A date without a time is written as `"yyyy-MM-dd"` (a `DateOnly`, .NET 7 and later) instead of a datetime at midnight.
    pub date_only: bool,
    /// Doubles as .NET Core 3.1 writes them (see [`WriteOptions::core3`]).
    pub core3: bool,
    /// `JsonNumberHandling.WriteAsString`: every number (integer, double, decimal) is written as a string.
    pub numbers_as_strings: bool,
}

/// Why `System.Text.Json` refuses a document; set by the writer in its STJ style, read with [`Writer::error`] or [`Writer::finish`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum WriteError {
    /// NaN or an infinity (`JsonSerializer` throws `ArgumentException`; with `numbers_as_strings` they are written as `"NaN"`, `"Infinity"`, `"-Infinity"`).
    NonFiniteNumber,
    /// A value inside the 64th nested array or object (`JsonException`: the default `MaxDepth` of 64).
    DepthExceeded,
    /// An integer that does not fit 64 bits: `System.Text.Json` has no number type for it.
    IntegerTooLarge,
    /// A value that this style cannot write.
    Unsupported,
}

impl std::fmt::Display for WriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            WriteError::NonFiniteNumber => {
                "NaN and the infinities cannot be written as a JSON number"
            }
            WriteError::DepthExceeded => "arrays and objects are nested too deep (the limit is 64)",
            WriteError::IntegerTooLarge => "an integer of more than 64 bits cannot be written",
            WriteError::Unsupported => "this value cannot be written in this style",
        })
    }
}

impl std::error::Error for WriteError {}

/// `JsonSerializerOptions.MaxDepth`: 64 nested arrays or objects are accepted, but no value (not even a number) can be written inside the 64th.
const STJ_DEPTH: u32 = 64;

/// A date and time as .NET writes it: ticks are 100 ns units (7 digits of fraction).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateTime {
    /// 1 to 9999.
    pub year: i32,
    /// 1 to 12.
    pub month: u32,
    /// 1 to 31.
    pub day: u32,
    /// 0 to 23.
    pub hour: u32,
    /// 0 to 59.
    pub minute: u32,
    /// 0 to 59.
    pub second: u32,
    /// 0 to 9,999,999.
    pub ticks: u32,
    /// The suffix: none, `Z` or an offset.
    pub zone: Zone,
}

/// Writes JSON text into a buffer.
///
/// The methods are used in document order. Inside an object each value is preceded by [`Writer::key`] (or [`Writer::key_text`]); the writer puts the
/// commas. It does not check that a document is well formed: a binding that calls the methods out of order gets text that is not JSON, nothing
/// worse. It never fails and never panics.
#[derive(Debug)]
pub struct Writer {
    out: Vec<u8>,
    options: WriteOptions,
    /// A value or a member was written at this level: the next one needs a comma.
    comma: bool,
    /// The `System.Text.Json` style (`None`: Newtonsoft.Json).
    stj: Option<Stj>,
    /// Arrays and objects open now, and the depth from which a value is refused (`u32::MAX`: never, in the Newtonsoft style).
    depth: u32,
    limit: u32,
    /// The first value the style refused.
    error: Option<WriteError>,
}

#[derive(Clone, Copy, Debug)]
struct Stj {
    options: StjOptions,
}

/// `"key":` escaped as `System.Text.Json` does, appended to `out`: the stored form for a binding that writes in the STJ style.
pub fn key_to_text_stj(key: &str, out: &mut Vec<u8>) {
    write_str_stj(out, key);
    out.push(b':');
}

/// `"key":` with the string escaped, appended to `out`: the text that [`Writer::key_text`] takes back, for a binding that keeps keys it has already escaped.
pub fn key_to_text(key: &str, out: &mut Vec<u8>) {
    write_str(out, key);
    out.push(b':');
}

impl Writer {
    /// A writer with room for `capacity` bytes.
    #[must_use]
    pub fn new(options: WriteOptions, capacity: usize) -> Self {
        Writer {
            out: Vec::with_capacity(capacity),
            options,
            comma: false,
            stj: None,
            depth: 0,
            limit: u32::MAX,
            error: None,
        }
    }

    /// A writer that produces the text `System.Text.Json` writes, with room for `capacity` bytes. A value it refuses (NaN, 64 levels of nesting, an integer of more than 64 bits)
    /// is still written as far as possible and the first reason is kept: look at [`Writer::error`] or use [`Writer::finish`].
    #[must_use]
    pub fn stj(options: StjOptions, capacity: usize) -> Self {
        Writer {
            out: Vec::with_capacity(capacity),
            options: WriteOptions {
                date_only: options.date_only,
                core3: options.core3,
            },
            comma: false,
            stj: Some(Stj { options }),
            depth: 0,
            limit: STJ_DEPTH,
            error: None,
        }
    }

    /// The first reason `System.Text.Json` would have refused what was written, if any (for the Newtonsoft style only [`Writer::single`] can set it).
    #[must_use]
    pub fn error(&self) -> Option<WriteError> {
        self.error
    }

    /// The text written, or the error of [`Writer::error`].
    ///
    /// # Errors
    /// The first value `System.Text.Json` would have refused.
    pub fn finish(self) -> Result<Vec<u8>, WriteError> {
        match self.error() {
            Some(e) => Err(e),
            None => Ok(self.out),
        }
    }

    fn fail(&mut self, e: WriteError) {
        self.error.get_or_insert(e);
    }

    /// Opens a quote around a number in the `WriteAsString` mode.
    #[inline]
    fn quote_numbers(&self) -> bool {
        matches!(
            self.stj,
            Some(Stj {
                options: StjOptions {
                    numbers_as_strings: true,
                    ..
                },
                ..
            })
        )
    }

    /// The text written so far.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.out
    }

    /// The text written, consuming the writer.
    #[must_use]
    pub fn into_bytes(self) -> Vec<u8> {
        self.out
    }

    /// The options the writer was made with.
    #[must_use]
    pub fn options(&self) -> WriteOptions {
        self.options
    }

    /// Before a value or a member: the comma it needs.
    #[inline]
    fn start(&mut self) {
        if self.comma {
            self.out.push(b',');
        }
        // System.Text.Json refuses any value (a number as well as an array) written inside the 64th nested array or object.
        if self.depth >= self.limit {
            self.too_deep();
        }
    }

    #[cold]
    fn too_deep(&mut self) {
        self.error.get_or_insert(WriteError::DepthExceeded);
    }

    /// After a value: the next one needs a comma.
    #[inline]
    fn end(&mut self) {
        self.comma = true;
    }

    /// `null`.
    pub fn null(&mut self) {
        self.start();
        self.out.extend_from_slice(b"null");
        self.end();
    }

    /// `true` or `false`.
    pub fn boolean(&mut self, value: bool) {
        self.start();
        self.out
            .extend_from_slice(if value { b"true" } else { b"false" });
        self.end();
    }

    /// An integer.
    pub fn int(&mut self, value: i64) {
        if self.stj.is_some() {
            return self.number_stj(itoa::Buffer::new().format(value).as_bytes());
        }
        self.start();
        self.out
            .extend_from_slice(itoa::Buffer::new().format(value).as_bytes());
        self.end();
    }

    /// A number in the `System.Text.Json` style: quoted with `numbers_as_strings`.
    #[inline(never)]
    fn number_stj(&mut self, digits: &[u8]) {
        self.start();
        let q = self.quote_numbers();
        if q {
            self.out.push(b'"');
        }
        self.out.extend_from_slice(digits);
        if q {
            self.out.push(b'"');
        }
        self.end();
    }

    /// An integer that needs 64 bits and no sign.
    pub fn uint(&mut self, value: u64) {
        if self.stj.is_some() {
            return self.number_stj(itoa::Buffer::new().format(value).as_bytes());
        }
        self.start();
        self.out
            .extend_from_slice(itoa::Buffer::new().format(value).as_bytes());
        self.end();
    }

    /// An integer of any size, from its decimal digits (an optional `-` and digits: the caller guarantees it).
    ///
    /// In the `System.Text.Json` style an integer that does not fit an `i64` or a `u64` is an error ([`WriteError::IntegerTooLarge`]).
    pub fn integer_text(&mut self, digits: &str) {
        if self.stj.is_some() {
            if digits.parse::<i64>().is_err() && digits.parse::<u64>().is_err() {
                self.fail(WriteError::IntegerTooLarge);
            }
            return self.number_stj(digits.as_bytes());
        }
        self.start();
        self.out.extend_from_slice(digits.as_bytes());
        self.end();
    }

    /// A double, the way .NET writes it (`1.0`, `1E-05`, `"NaN"`).
    ///
    /// In the `System.Text.Json` style a whole value has no `.0` (`1`), and NaN and the infinities are an error ([`WriteError::NonFiniteNumber`]).
    pub fn float(&mut self, value: f64) {
        if self.stj.is_some() {
            return self.float_stj(value);
        }
        self.start();
        write_f64(&mut self.out, value, self.options.core3);
        self.end();
    }

    #[inline(never)]
    fn float_stj(&mut self, value: f64) {
        self.start();
        let q = self.quote_numbers();
        if q {
            self.out.push(b'"');
        }
        if !write_f64_stj(&mut self.out, value, self.options.core3) {
            if q {
                self.out.extend_from_slice(non_finite_name(value));
            } else {
                self.fail(WriteError::NonFiniteNumber);
            }
        }
        if q {
            self.out.push(b'"');
        }
        self.end();
    }

    /// A 32-bit float (`System.Text.Json` style only: the Newtonsoft form of a float is not measured, so the other style records [`WriteError::Unsupported`]).
    pub fn single(&mut self, value: f32) {
        self.start();
        if self.stj.is_some() {
            let q = self.quote_numbers();
            if q {
                self.out.push(b'"');
            }
            if self.options.core3 {
                // The digits of a float on .NET Core 3.x differ from the shortest ones in about 1 case in 700: not imitated.
                self.fail(WriteError::Unsupported);
            } else if !write_f32_stj(&mut self.out, value) {
                if q {
                    self.out
                        .extend_from_slice(non_finite_name(f64::from(value)));
                } else {
                    self.fail(WriteError::NonFiniteNumber);
                }
            }
            if q {
                self.out.push(b'"');
            }
        } else {
            self.fail(WriteError::Unsupported);
        }
        self.end();
    }

    /// A decimal with its scale kept (`1.50` stays `1.50`; a whole value gets `.0`).
    ///
    /// In the `System.Text.Json` style a whole value has no `.0` (`1.50` stays, `3` stays `3`).
    pub fn decimal(&mut self, value: &Decimal) {
        if self.stj.is_some() {
            return self.decimal_stj(value);
        }
        self.start();
        write_decimal(
            &mut self.out,
            value.is_negative(),
            value.mantissa(),
            value.scale(),
        );
        self.end();
    }

    #[inline(never)]
    fn decimal_stj(&mut self, value: &Decimal) {
        self.start();
        let q = self.quote_numbers();
        if q {
            self.out.push(b'"');
        }
        write_decimal_stj(
            &mut self.out,
            value.is_negative(),
            value.mantissa(),
            value.scale(),
        );
        if q {
            self.out.push(b'"');
        }
        self.end();
    }

    /// A string, escaped as Newtonsoft.Json does (or as the default encoder of `System.Text.Json`: every non-ASCII character and `& \' + < > \`` as `\uXXXX`).
    pub fn string(&mut self, value: &str) {
        if self.stj.is_some() {
            return self.string_stj(value);
        }
        self.start();
        write_str(&mut self.out, value);
        self.end();
    }

    #[inline(never)]
    fn string_stj(&mut self, value: &str) {
        self.start();
        write_str_stj(&mut self.out, value);
        self.end();
    }

    /// A date without a time, as the options say.
    pub fn date(&mut self, year: i32, month: u32, day: u32) {
        self.start();
        if self.options.date_only {
            // Years are 1 to 9999: four digits.
            let _ = write!(self.out, "\"{year:04}-{month:02}-{day:02}\"");
        } else {
            write_datetime_ticks(&mut self.out, year, month, day, 0, 0, 0, 0, Zone::None);
        }
        self.end();
    }

    /// A date and time.
    pub fn datetime(&mut self, value: &DateTime) {
        self.start();
        write_datetime_ticks(
            &mut self.out,
            value.year,
            value.month,
            value.day,
            value.hour,
            value.minute,
            value.second,
            value.ticks,
            value.zone,
        );
        self.end();
    }

    /// JSON text that is inserted as it is, without any check: the caller owns its validity.
    pub fn raw(&mut self, text: &str) {
        self.start();
        self.out.extend_from_slice(text.as_bytes());
        self.end();
    }

    /// Opens an array.
    pub fn begin_array(&mut self) {
        self.start();
        self.out.push(b'[');
        self.comma = false;
        self.open();
    }

    /// Closes an array.
    pub fn end_array(&mut self) {
        self.out.push(b']');
        self.close();
        self.end();
    }

    /// Opens an object.
    pub fn begin_object(&mut self) {
        self.start();
        self.out.push(b'{');
        self.comma = false;
        self.open();
    }

    /// Closes an object.
    pub fn end_object(&mut self) {
        self.out.push(b'}');
        self.close();
        self.end();
    }

    #[inline]
    fn open(&mut self) {
        self.depth = self.depth.saturating_add(1);
    }

    #[inline]
    fn close(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    /// The name of the next member of an object: its value follows.
    pub fn key(&mut self, name: &str) {
        if self.stj.is_some() {
            return self.key_stj(name);
        }
        self.start();
        key_to_text(name, &mut self.out);
        self.comma = false;
    }

    #[inline(never)]
    fn key_stj(&mut self, name: &str) {
        self.start();
        key_to_text_stj(name, &mut self.out);
        self.comma = false;
    }

    /// The same as [`Writer::key`] for a name already escaped by [`key_to_text`].
    pub fn key_text(&mut self, text: &[u8]) {
        self.start();
        self.out.extend_from_slice(text);
        self.comma = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(f: impl FnOnce(&mut Writer)) -> String {
        let mut w = Writer::new(WriteOptions::default(), 0);
        f(&mut w);
        String::from_utf8(w.into_bytes()).unwrap()
    }

    #[test]
    fn commas_follow_the_nesting() {
        let d: Decimal = "1.50".parse().unwrap();
        let t = text(|w| {
            w.begin_object();
            w.key("a");
            w.begin_array();
            w.int(1);
            w.boolean(true);
            w.begin_object();
            w.end_object();
            w.begin_array();
            w.end_array();
            w.null();
            w.end_array();
            w.key("b");
            w.decimal(&d);
            w.key("c");
            w.string("x\"y");
            w.end_object();
        });
        assert_eq!(t, r#"{"a":[1,true,{},[],null],"b":1.50,"c":"x\"y"}"#);
    }

    #[test]
    fn a_single_value_has_no_comma() {
        assert_eq!(text(|w| w.float(1.0)), "1.0");
        assert_eq!(
            text(|w| w.integer_text("-12345678901234567890123")),
            "-12345678901234567890123"
        );
        assert_eq!(text(|w| w.uint(u64::MAX)), "18446744073709551615");
        assert_eq!(text(|w| w.raw("{\"x\": 1}")), "{\"x\": 1}");
    }

    #[test]
    fn dates_follow_the_option() {
        let day = |date_only| {
            let mut w = Writer::new(
                WriteOptions {
                    date_only,
                    core3: false,
                },
                0,
            );
            w.date(2026, 12, 1);
            String::from_utf8(w.into_bytes()).unwrap()
        };
        assert_eq!(day(false), "\"2026-12-01T00:00:00\"");
        assert_eq!(day(true), "\"2026-12-01\"");
    }

    #[test]
    fn a_stored_key_is_written_like_a_key() {
        let mut stored = Vec::new();
        key_to_text("k\u{e9}\"", &mut stored);
        let t = text(|w| {
            w.begin_object();
            w.key("first");
            w.int(1);
            w.key_text(&stored);
            w.int(2);
            w.end_object();
        });
        assert_eq!(t, "{\"first\":1,\"k\u{e9}\\\"\":2}");
    }

    fn stj(options: StjOptions, f: impl FnOnce(&mut Writer)) -> Result<String, WriteError> {
        let mut w = Writer::stj(options, 0);
        f(&mut w);
        w.finish().map(|b| String::from_utf8(b).unwrap())
    }

    #[test]
    fn stj_writes_what_system_text_json_writes() {
        let d: Decimal = "1.50".parse().unwrap();
        let whole: Decimal = "3".parse().unwrap();
        let t = stj(StjOptions::default(), |w| {
            w.begin_object();
            w.key("k\u{e9}<");
            w.begin_array();
            w.float(1.0);
            w.float(-0.0);
            w.float(1e17);
            w.float(0.00001);
            w.decimal(&d);
            w.decimal(&whole);
            w.string("a\"b&c'd+e`f\u{7f}\u{e9}\u{1f600}\n");
            w.int(-5);
            w.null();
            w.end_array();
            w.end_object();
        });
        assert_eq!(
            t.unwrap(),
            r#"{"k\u00E9\u003C":[1,-0,1E+17,1E-05,1.50,3,"a\u0022b\u0026c\u0027d\u002Be\u0060f\u007F\u00E9\uD83D\uDE00\n",-5,null]}"#
        );
    }

    #[test]
    fn stj_can_write_numbers_as_strings() {
        let d: Decimal = "1.50".parse().unwrap();
        let t = stj(
            StjOptions {
                numbers_as_strings: true,
                ..StjOptions::default()
            },
            |w| {
                w.begin_array();
                w.int(1);
                w.float(2.5);
                w.float(f64::NAN);
                w.float(f64::NEG_INFINITY);
                w.decimal(&d);
                w.boolean(true);
                w.string("1");
                w.end_array();
            },
        );
        assert_eq!(
            t.unwrap(),
            r#"["1","2.5","NaN","-Infinity","1.50",true,"1"]"#
        );
    }

    #[test]
    fn stj_refuses_what_system_text_json_refuses() {
        assert_eq!(
            stj(StjOptions::default(), |w| w.float(f64::NAN)),
            Err(WriteError::NonFiniteNumber)
        );
        assert_eq!(
            stj(StjOptions::default(), |w| w.float(f64::INFINITY)),
            Err(WriteError::NonFiniteNumber)
        );
        assert_eq!(
            stj(StjOptions::default(), |w| w
                .integer_text("18446744073709551616")),
            Err(WriteError::IntegerTooLarge)
        );
        assert_eq!(
            stj(StjOptions::default(), |w| w
                .integer_text("18446744073709551615"))
            .unwrap(),
            "18446744073709551615"
        );
        let nested = |n: usize, leaf: bool| {
            stj(StjOptions::default(), |w| {
                for _ in 0..n {
                    w.begin_array();
                }
                if leaf {
                    w.null();
                }
                for _ in 0..n {
                    w.end_array();
                }
            })
        };
        assert!(nested(63, true).is_ok());
        assert_eq!(nested(64, true), Err(WriteError::DepthExceeded)); // a value inside the 64th array
        assert!(nested(64, false).is_ok()); // the 64th array itself is fine
        assert_eq!(nested(65, false), Err(WriteError::DepthExceeded));
        // The Newtonsoft style has no limit and never fails.
        let mut w = Writer::new(WriteOptions::default(), 0);
        w.float(f64::NAN);
        assert!(w.error().is_none());
        assert_eq!(w.bytes(), b"\"NaN\"");
    }

    #[test]
    fn a_float_is_only_written_in_the_stj_style() {
        assert_eq!(
            stj(StjOptions::default(), |w| w.single(1.5)).unwrap(),
            "1.5"
        );
        assert_eq!(
            stj(StjOptions::default(), |w| w.single(1_677_721_600.0)).unwrap(),
            "1.6777216E+09"
        );
        assert_eq!(
            stj(StjOptions::default(), |w| w.single(167_772_200.0)).unwrap(),
            "167772200"
        );
        let mut w = Writer::new(WriteOptions::default(), 0);
        w.single(1.5);
        assert_eq!(w.error(), Some(WriteError::Unsupported));
    }
}
