//! The JSON writer: every byte that `dumps` produces is decided here. A binding walks its own objects and calls the methods below in
//! document order; it never writes a comma, a quote or a digit itself.

use super::fmt::{write_datetime_ticks, write_decimal, write_f64, write_str, Zone};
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
        }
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
        self.start();
        self.out
            .extend_from_slice(itoa::Buffer::new().format(value).as_bytes());
        self.end();
    }

    /// An integer that needs 64 bits and no sign.
    pub fn uint(&mut self, value: u64) {
        self.start();
        self.out
            .extend_from_slice(itoa::Buffer::new().format(value).as_bytes());
        self.end();
    }

    /// An integer of any size, from its decimal digits (an optional `-` and digits: the caller guarantees it).
    pub fn integer_text(&mut self, digits: &str) {
        self.start();
        self.out.extend_from_slice(digits.as_bytes());
        self.end();
    }

    /// A double, the way .NET writes it (`1.0`, `1E-05`, `"NaN"`).
    pub fn float(&mut self, value: f64) {
        self.start();
        write_f64(&mut self.out, value, self.options.core3);
        self.end();
    }

    /// A decimal with its scale kept (`1.50` stays `1.50`; a whole value gets `.0`).
    pub fn decimal(&mut self, value: &Decimal) {
        self.start();
        write_decimal(
            &mut self.out,
            value.is_negative(),
            value.mantissa(),
            value.scale(),
        );
        self.end();
    }

    /// A string, escaped as Newtonsoft.Json does.
    pub fn string(&mut self, value: &str) {
        self.start();
        write_str(&mut self.out, value);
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
    }

    /// Closes an array.
    pub fn end_array(&mut self) {
        self.out.push(b']');
        self.end();
    }

    /// Opens an object.
    pub fn begin_object(&mut self) {
        self.start();
        self.out.push(b'{');
        self.comma = false;
    }

    /// Closes an object.
    pub fn end_object(&mut self) {
        self.out.push(b'}');
        self.end();
    }

    /// The name of the next member of an object: its value follows.
    pub fn key(&mut self, name: &str) {
        self.start();
        key_to_text(name, &mut self.out);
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
}
