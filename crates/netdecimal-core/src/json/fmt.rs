//! Text forms of the .NET / Newtonsoft.Json writer: doubles, strings, dates and decimals. Pure functions on Rust types, appending to a buffer.

/// The shortest round-trip digits of a finite, non-zero double as `{:e}` writes them (`d.ddde-5`, `de22`), and of two equally
/// short candidates the one nearest to the exact value, a tie going to the even digit, as .NET does: the double
/// `1216769381337202.25` is `1216769381337202.2`, not `...202.3`.
fn shortest(x: f64) -> String {
    let s = format!("{x:e}");
    let digits = s
        .bytes()
        .take_while(|b| *b != b'e')
        .filter(u8::is_ascii_digit)
        .count();
    // A tie needs more digits than a double holds exactly, so shorter texts are already right.
    if digits >= 16 {
        let nearest = format!("{x:.*e}", digits - 1); // exact rounding, ties to even
        if nearest.parse() == Ok(x) {
            return nearest;
        }
    }
    s
}

/// Whether the shortest digits `s` (as `{:e}` writes them) sit exactly halfway between `x` and a neighbouring double. A text that
/// parses back to `x` can only be there when `x` is a whole number of 2^53 or more (a smaller one needs more than 17 digits).
///
/// The text `D = m * 10^q` is halfway when it is an odd multiple of half a unit in the last place: `D = (2M +- 1) * 2^(e-1)`
/// for `x = M * 2^e`. Below a power of two the neighbour is closer, so there it is a quarter.
fn is_midpoint(x: f64, s: &str) -> bool {
    let a = x.abs();
    if a < 9_007_199_254_740_992.0 {
        return false;
    }
    let (mant, exp) = s.split_once('e').expect("LowerExp always has an exponent");
    let exp: i32 = exp.parse().expect("exponent is an integer");
    let digits: String = mant.chars().filter(char::is_ascii_digit).collect();
    let mut m: u128 = digits.parse().expect("at most 17 digits");
    let q = exp - (digits.len() as i32 - 1);
    // A text with a fraction is a binary number only if the powers of five of its denominator divide the digits.
    for _ in q..0 {
        if !m.is_multiple_of(5) {
            return false;
        }
        m /= 5;
    }
    let valuation = m.trailing_zeros() as i32 + q;
    let bits = a.to_bits();
    let biased = (bits >> 52) as i32;
    let e = biased - 1075; // a = M * 2^e, M of 53 bits
    if valuation == e - 1 {
        return true;
    }
    // A power of two has the closer neighbour below: the text is a tie there only when it lies under `a`.
    if bits & ((1 << 52) - 1) == 0 && valuation == e - 2 {
        return digits_below(a, &digits, q);
    }
    false
}

/// Whether the whole number `digits * 10^q` (q of 0 or more) is smaller than the whole number `a`.
fn digits_below(a: f64, digits: &str, q: i32) -> bool {
    if q < 0 {
        return false;
    }
    let mut d = digits.trim_start_matches('0').to_string();
    d.push_str(&"0".repeat(q as usize));
    let exact = format!("{a:.0}");
    (d.len(), d.as_str()) < (exact.len(), exact.as_str())
}

/// The digits .NET Core 3.0 and 3.1 write: the shortest text strictly inside the interval of the double. `shortest` accepts a text
/// exactly halfway to the next double (the parser reads it back as `x`, ties to even); Core 3.x does not, and writes the shortest
/// text that is closer than that (16 or 17 digits). Measured on 1,000,000 doubles: 3,623 differ from `shortest`, all of them ties.
fn shortest_core3(x: f64) -> String {
    let s = shortest(x);
    if !is_midpoint(x, &s) {
        return s;
    }
    let keep = |t: &str| -> (String, i32) {
        let (m, e) = t.split_once('e').expect("LowerExp always has an exponent");
        let d: String = m.chars().filter(char::is_ascii_digit).collect();
        (
            d.trim_end_matches('0').to_string(),
            e.parse().expect("exponent"),
        )
    };
    let (tie_digits, tie_exp) = keep(&s);
    let n = s
        .bytes()
        .take_while(|b| *b != b'e')
        .filter(u8::is_ascii_digit)
        .count();
    for k in n + 1..=17 {
        let cand = format!("{x:.*e}", k - 1);
        let (d, e) = keep(&cand);
        if d != tie_digits || e != tie_exp {
            let neg = if x < 0.0 { "-" } else { "" };
            let mant = if d.len() > 1 {
                format!("{}.{}", &d[..1], &d[1..])
            } else {
                d
            };
            return format!("{neg}{mant}e{e}");
        }
    }
    s
}

/// Appends a double as `Newtonsoft.Json` writes it (default settings, .NET Core 3.0+ `double.ToString("R")`, then `EnsureDecimalPlace`).
///
/// Shortest round-trip digits; scientific form (`E`, sign, at least two exponent digits) when the decimal exponent is 17 or more,
/// or below -4 (checked against .NET 8; .NET Framework formats doubles differently and is not imitated; `core3` writes the digits of
/// .NET Core 3.0 and 3.1, see `shortest_core3`); `.0` appended when the text has neither `.` nor `E`; `NaN` and the infinities as quoted strings.
pub(super) fn write_f64(out: &mut Vec<u8>, x: f64, core3: bool) {
    if x.is_nan() {
        out.extend_from_slice(b"\"NaN\"");
        return;
    }
    if x.is_infinite() {
        out.extend_from_slice(if x > 0.0 {
            b"\"Infinity\""
        } else {
            b"\"-Infinity\""
        });
        return;
    }
    if x == 0.0 {
        out.extend_from_slice(if x.is_sign_negative() {
            b"-0.0"
        } else {
            b"0.0"
        });
        return;
    }
    // Fast path: ryu's shortest digits are already in the .NET form between 1e-4 and 1e15 (fixed notation, ".0" for whole numbers).
    let a = x.abs();
    if (1e-4..1e15).contains(&a) {
        let mut buf = ryu::Buffer::new();
        let text = buf.format_finite(x);
        // 17 characters or more can mean 16 digits or more, where the last one needs the tie rule of `shortest`.
        if text.len() < 17 {
            out.extend_from_slice(text.as_bytes());
            return;
        }
    }
    let s = if core3 {
        shortest_core3(x)
    } else {
        shortest(x)
    };
    layout(out, &s, 17);
}

/// The .NET layout of shortest digits given as `{:e}` writes them (`d.ddde-5`): fixed notation for a decimal exponent from -4 up to `fixed_below - 1`, else `E+17`;
/// `.0` for a whole number. A double goes scientific from 17, a float from 9 (`1.6777216E+09`).
fn layout(out: &mut Vec<u8>, s: &str, fixed_below: i32) {
    let (mant, exp) = s.split_once('e').expect("LowerExp always has an exponent");
    let exp: i32 = exp.parse().expect("exponent is an integer");
    let (neg, mant) = match mant.strip_prefix('-') {
        Some(m) => (true, m),
        None => (false, mant),
    };
    let digits: Vec<u8> = mant.bytes().filter(|b| *b != b'.').collect();
    if neg {
        out.push(b'-');
    }
    if !(-4..fixed_below).contains(&exp) {
        out.push(digits[0]);
        if digits.len() > 1 {
            out.push(b'.');
            out.extend_from_slice(&digits[1..]);
        }
        out.push(b'E');
        out.push(if exp < 0 { b'-' } else { b'+' });
        let e = exp.unsigned_abs();
        if e < 10 {
            out.push(b'0');
        }
        out.extend_from_slice(e.to_string().as_bytes());
    } else if exp >= 0 {
        let int_len = exp as usize + 1;
        if digits.len() <= int_len {
            out.extend_from_slice(&digits);
            out.resize(out.len() + (int_len - digits.len()), b'0');
            out.extend_from_slice(b".0");
        } else {
            out.extend_from_slice(&digits[..int_len]);
            out.push(b'.');
            out.extend_from_slice(&digits[int_len..]);
        }
    } else {
        out.extend_from_slice(b"0.");
        out.resize(out.len() + (-exp - 1) as usize, b'0');
        out.extend_from_slice(&digits);
    }
}

/// A double as `System.Text.Json` writes it: the digits and the layout of Newtonsoft without the `.0` of a whole number (`1`, `-0`, `1E+17`). `false` (and nothing
/// written) for NaN and the infinities, which `JsonSerializer` refuses.
pub(super) fn write_f64_stj(out: &mut Vec<u8>, x: f64, core3: bool) -> bool {
    if !x.is_finite() {
        return false;
    }
    write_f64(out, x, core3);
    if out.ends_with(b".0") {
        out.truncate(out.len() - 2);
    }
    true
}

/// NaN and the infinities as `JsonNumberHandling.WriteAsString` writes them, without quotes (the caller adds them).
pub(super) fn non_finite_name(x: f64) -> &'static [u8] {
    if x.is_nan() {
        b"NaN"
    } else if x > 0.0 {
        b"Infinity"
    } else {
        b"-Infinity"
    }
}

/// A float as `System.Text.Json` writes it: the shortest digits of the 32-bit value, in the layout of a double. `false` for NaN and the infinities.
pub(super) fn write_f32_stj(out: &mut Vec<u8>, x: f32) -> bool {
    if !x.is_finite() {
        return false;
    }
    if x == 0.0 {
        out.extend_from_slice(if x.is_sign_negative() { b"-0" } else { b"0" });
        return true;
    }
    // Of two equally short texts .NET writes the one nearest to the exact value, a tie going to the even digit (`3359763.25` is `3359763.2`), as for a double.
    let mut s = format!("{x:e}");
    let digits = s
        .bytes()
        .take_while(|b| *b != b'e')
        .filter(u8::is_ascii_digit)
        .count();
    if digits >= 2 {
        let nearest = format!("{x:.*e}", digits - 1);
        if nearest.parse() == Ok(x) {
            s = nearest;
        }
    }
    layout(out, &s, 9);
    if out.ends_with(b".0") {
        out.truncate(out.len() - 2);
    }
    true
}

const HEX: &[u8; 16] = b"0123456789abcdef";

/// 0: copied as is; 1: ASCII character to escape; 2: possible `U+0085` (`C2 85`); 3: possible `U+2028`/`U+2029` (`E2 80 A8/A9`).
static CLASS: [u8; 256] = {
    let mut t = [0u8; 256];
    let mut i = 0;
    while i < 0x20 {
        t[i] = 1;
        i += 1;
    }
    t[b'"' as usize] = 1;
    t[b'\\' as usize] = 1;
    t[0xC2] = 2;
    t[0xE2] = 3;
    t
};

fn escape_ascii(out: &mut Vec<u8>, c: u8) {
    match c {
        b'"' => out.extend_from_slice(b"\\\""),
        b'\\' => out.extend_from_slice(b"\\\\"),
        8 => out.extend_from_slice(b"\\b"),
        9 => out.extend_from_slice(b"\\t"),
        10 => out.extend_from_slice(b"\\n"),
        12 => out.extend_from_slice(b"\\f"),
        13 => out.extend_from_slice(b"\\r"),
        _ => {
            out.extend_from_slice(b"\\u00");
            out.push(HEX[(c >> 4) as usize]);
            out.push(HEX[(c & 15) as usize]);
        }
    }
}

/// Appends `s` as a JSON string, escaped as Newtonsoft `StringEscapeHandling.Default`: `"`, `\`, the control characters below
/// U+0020 (`\b \t \n \f \r`, else `\u00xx` in lower case), and U+0085, U+2028, U+2029 (`\u0085` ...). Everything else, including
/// `<`, `>`, `&`, `'`, U+007F and non-ASCII text, is written as is (UTF-8).
pub(super) fn write_str(out: &mut Vec<u8>, s: &str) {
    out.push(b'"');
    let b = s.as_bytes();
    let mut start = 0;
    let mut i = 0;
    while i < b.len() {
        // Plain ASCII runs, 8 bytes at a time: no byte below 0x20, no quote, no backslash, no high bit.
        while i + 8 <= b.len() {
            let w = u64::from_le_bytes(b[i..i + 8].try_into().unwrap());
            const ONES: u64 = 0x0101_0101_0101_0101;
            let lt20 = w.wrapping_sub(ONES * 0x20) & !w;
            let q = (w ^ (ONES * 0x22)).wrapping_sub(ONES) & !(w ^ (ONES * 0x22));
            let bs = (w ^ (ONES * 0x5C)).wrapping_sub(ONES) & !(w ^ (ONES * 0x5C));
            if (lt20 | q | bs | w) & (ONES * 0x80) != 0 {
                break;
            }
            i += 8;
        }
        if i >= b.len() {
            break;
        }
        match CLASS[b[i] as usize] {
            0 => i += 1,
            1 => {
                out.extend_from_slice(&b[start..i]);
                escape_ascii(out, b[i]);
                i += 1;
                start = i;
            }
            2 => {
                if b.get(i + 1) == Some(&0x85) {
                    out.extend_from_slice(&b[start..i]);
                    out.extend_from_slice(b"\\u0085");
                    i += 2;
                    start = i;
                } else {
                    i += 1;
                }
            }
            _ => {
                if b.get(i + 1) == Some(&0x80) && matches!(b.get(i + 2), Some(0xA8 | 0xA9)) {
                    out.extend_from_slice(&b[start..i]);
                    out.extend_from_slice(if b[i + 2] == 0xA8 {
                        b"\\u2028"
                    } else {
                        b"\\u2029"
                    });
                    i += 3;
                    start = i;
                } else {
                    i += 1;
                }
            }
        }
    }
    out.extend_from_slice(&b[start..]);
    out.push(b'"');
}

/// Appends `s` as a JSON string, escaped as the default `JavaScriptEncoder` of `System.Text.Json` does: `"` is `\u0022`, `\` is `\\`, the control characters are `\b \t \n \f \r`
/// or `\u00XX`, and so are `& ' + < > \`` and U+007F; every character above U+007F is written as `\uXXXX` (upper case hex, a surrogate pair for an astral character).
pub(super) fn write_str_stj(out: &mut Vec<u8>, s: &str) {
    out.push(b'"');
    let mut start = 0;
    for (i, c) in s.char_indices() {
        let plain = c.is_ascii()
            && !matches!(
                c,
                '\u{0}'..='\u{1f}' | '"' | '&' | '\'' | '+' | '<' | '>' | '\\' | '`' | '\u{7f}'
            );
        if plain {
            continue;
        }
        out.extend_from_slice(&s.as_bytes()[start..i]);
        start = i + c.len_utf8();
        match c {
            '\\' => out.extend_from_slice(b"\\\\"),
            '\u{8}' => out.extend_from_slice(b"\\b"),
            '\t' => out.extend_from_slice(b"\\t"),
            '\n' => out.extend_from_slice(b"\\n"),
            '\u{c}' => out.extend_from_slice(b"\\f"),
            '\r' => out.extend_from_slice(b"\\r"),
            _ => {
                let mut units = [0u16; 2];
                for u in c.encode_utf16(&mut units) {
                    out.extend_from_slice(b"\\u");
                    for shift in [12, 8, 4, 0] {
                        out.push(HEX_UPPER[((*u >> shift) & 15) as usize]);
                    }
                }
            }
        }
    }
    out.extend_from_slice(&s.as_bytes()[start..]);
    out.push(b'"');
}

const HEX_UPPER: &[u8; 16] = b"0123456789ABCDEF";

/// A decimal as `System.Text.Json` writes it: `decimal.ToString()`, scale kept and no `.0` added to a whole value; the sign of a zero is dropped.
pub(super) fn write_decimal_stj(out: &mut Vec<u8>, neg: bool, mantissa: u128, scale: u32) {
    let before = out.len();
    write_decimal(out, neg && mantissa != 0, mantissa, scale);
    if scale == 0 {
        debug_assert!(out[before..].ends_with(b".0"));
        out.truncate(out.len() - 2);
    }
}

fn two(out: &mut Vec<u8>, v: u32) {
    out.push(b'0' + (v / 10) as u8);
    out.push(b'0' + (v % 10) as u8);
}

/// The time zone suffix of a date: none (`DateTimeKind.Unspecified`), `Z` (`DateTimeKind.Utc`) or `+HH:MM` (a `DateTimeOffset`,
/// which writes `+00:00` for UTC).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    /// No suffix (`DateTimeKind.Unspecified`).
    None,
    /// `Z`.
    Utc,
    /// `+HH:MM` or `-HH:MM`, in minutes east of UTC.
    Offset(i32),
}

/// `write_datetime` with the fraction in .NET ticks (7 digits, 100 ns).
#[allow(clippy::too_many_arguments)]
pub(super) fn write_datetime_ticks(
    out: &mut Vec<u8>,
    y: i32,
    mo: u32,
    d: u32,
    h: u32,
    mi: u32,
    s: u32,
    ticks: u32,
    zone: Zone,
) {
    out.push(b'"');
    two(out, (y / 100) as u32);
    two(out, (y % 100) as u32);
    out.push(b'-');
    two(out, mo);
    out.push(b'-');
    two(out, d);
    out.push(b'T');
    two(out, h);
    out.push(b':');
    two(out, mi);
    out.push(b':');
    two(out, s);
    if ticks != 0 {
        let mut f = format!("{ticks:07}");
        while f.ends_with('0') {
            f.pop();
        }
        out.push(b'.');
        out.extend_from_slice(f.as_bytes());
    }
    match zone {
        Zone::None => {}
        Zone::Utc => out.push(b'Z'),
        Zone::Offset(m) => {
            out.push(if m < 0 { b'-' } else { b'+' });
            let m = m.unsigned_abs();
            two(out, m / 60);
            out.push(b':');
            two(out, m % 60);
        }
    }
    out.push(b'"');
}

/// A decimal as `Newtonsoft.Json` writes it: scale kept (`1.50`, `0.0050`), and `.0` appended to a value of scale 0 (`-3.0`,
/// `EnsureDecimalPlace`). Straight into the buffer without a `String`.
pub(super) fn write_decimal(out: &mut Vec<u8>, neg: bool, mantissa: u128, scale: u32) {
    let mut buf = itoa::Buffer::new();
    let digits = buf.format(mantissa).as_bytes();
    let scale = scale as usize;
    if neg {
        out.push(b'-');
    }
    if scale == 0 {
        out.extend_from_slice(digits);
        out.extend_from_slice(b".0");
    } else if digits.len() > scale {
        let int = digits.len() - scale;
        out.extend_from_slice(&digits[..int]);
        out.push(b'.');
        out.extend_from_slice(&digits[int..]);
    } else {
        out.extend_from_slice(b"0.");
        out.resize(out.len() + (scale - digits.len()), b'0');
        out.extend_from_slice(digits);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(x: f64) -> String {
        let mut o = Vec::new();
        write_f64(&mut o, x, false);
        String::from_utf8(o).unwrap()
    }

    fn core3(x: f64) -> String {
        let mut o = Vec::new();
        write_f64(&mut o, x, true);
        String::from_utf8(o).unwrap()
    }

    #[test]
    fn doubles_as_dotnet_core_3() {
        // Recorded from Newtonsoft.Json on .NET Core 3.1.32 and on .NET 5 to 11.
        let x = f64::from_bits(0x4440_a787_fc61_368e);
        assert_eq!(core3(x), "6.144396000000001E+20");
        assert_eq!(f(x), "6.144396E+20");
        let y = f64::from_bits(0x43ff_22f5_f1c6_7e08);
        assert_eq!(core3(y), "3.5898015730400002E+19");
        assert_eq!(f(y), "3.58980157304E+19");
        let z = f64::from_bits(0xc350_d7ea_70fd_8b40);
        assert_eq!(core3(z), "-18964006181416192.0");
        assert_eq!(f(z), "-18964006181416190.0");
        // The rest is the same text as for the later versions.
        for v in [
            1.0,
            0.1,
            1e22,
            1e16,
            2f64.powi(53),
            2f64.powi(80),
            5e-324,
            f64::MAX,
            -123.456,
        ] {
            assert_eq!(core3(v), f(v), "{v}");
        }
    }

    #[test]
    fn doubles_as_newtonsoft() {
        assert_eq!(f(1.0), "1.0");
        assert_eq!(f(1.5), "1.5");
        assert_eq!(f(-0.0), "-0.0");
        assert_eq!(f(0.0001), "0.0001");
        assert_eq!(f(0.00001), "1E-05");
        assert_eq!(f(1e22), "1E+22");
        assert_eq!(f(1e14), "100000000000000.0");
        assert_eq!(f(1e15), "1000000000000000.0");
        assert_eq!(f(1e16), "10000000000000000.0");
        assert_eq!(f(1e17), "1E+17");
        assert_eq!(f(123456789012345680.0), "1.2345678901234568E+17");
        assert_eq!(f(12345678901234568.0), "12345678901234568.0");
        assert_eq!(f(1_216_769_381_337_202.0 + 0.25), "1216769381337202.2");
        assert_eq!(f(-(1_457_631_217_798_015.0 + 0.25)), "-1457631217798015.2");
        assert_eq!(f(-2.5e-7), "-2.5E-07");
        assert_eq!(f(1e100), "1E+100");
        assert_eq!(f(5e-324), "5E-324");
        assert_eq!(f(f64::NAN), "\"NaN\"");
        assert_eq!(f(f64::NEG_INFINITY), "\"-Infinity\"");
    }

    #[test]
    fn strings_as_newtonsoft() {
        let mut o = Vec::new();
        write_str(&mut o, "a\"b\\c\n\u{1f}\u{85}\u{2028}\u{2029}<>&'\u{7f}é");
        assert_eq!(
            String::from_utf8(o).unwrap(),
            "\"a\\\"b\\\\c\\n\\u001f\\u0085\\u2028\\u2029<>&'\u{7f}é\""
        );
    }
}
