//! Text forms of the .NET / Newtonsoft.Json writer: doubles, strings and dates. Pure functions on Rust types (no Python).

/// Appends a double as `Newtonsoft.Json` writes it (default settings, .NET Core 3.0+ `double.ToString("R")`, then `EnsureDecimalPlace`).
///
/// Shortest round-trip digits; scientific form (`E`, sign, at least two exponent digits) when the decimal exponent is 15 or more,
/// or below -4; `.0` appended when the text has neither `.` nor `E`; `NaN` and the infinities as quoted strings.
pub fn write_f64(out: &mut Vec<u8>, x: f64) {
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
        out.extend_from_slice(ryu::Buffer::new().format_finite(x).as_bytes());
        return;
    }
    // `{:e}` gives the shortest round-trip digits: "d.ddde-5", "d e 22", with a leading "-" for negatives.
    let s = format!("{x:e}");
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
    if !(-4..15).contains(&exp) {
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
pub fn write_str(out: &mut Vec<u8>, s: &str) {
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

fn two(out: &mut Vec<u8>, v: u32) {
    out.push(b'0' + (v / 10) as u8);
    out.push(b'0' + (v % 10) as u8);
}

/// Appends `"YYYY-MM-DDTHH:MM:SS[.f]"` plus `Z` or `+HH:MM` when `offset_min` is given: the fraction has up to 7 digits in
/// .NET (6 here, Python keeps microseconds), trailing zeros removed, and is absent when zero.
#[allow(clippy::too_many_arguments)]
pub fn write_datetime(
    out: &mut Vec<u8>,
    y: i32,
    mo: u32,
    d: u32,
    h: u32,
    mi: u32,
    s: u32,
    micro: u32,
    offset_min: Option<i32>,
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
    if micro != 0 {
        let mut f = format!("{micro:06}");
        while f.ends_with('0') {
            f.pop();
        }
        out.push(b'.');
        out.extend_from_slice(f.as_bytes());
    }
    match offset_min {
        None => {}
        Some(0) => out.push(b'Z'),
        Some(m) => {
            out.push(if m < 0 { b'-' } else { b'+' });
            let m = m.unsigned_abs();
            two(out, m / 60);
            out.push(b':');
            two(out, m % 60);
        }
    }
    out.push(b'"');
}

/// A decimal as `Decimal`'s `Display` writes it (scale kept: `1.50`, `0.0050`, `-3`), straight into the buffer without a `String`.
pub fn write_decimal(out: &mut Vec<u8>, neg: bool, mantissa: u128, scale: u32) {
    let mut buf = itoa::Buffer::new();
    let digits = buf.format(mantissa).as_bytes();
    let scale = scale as usize;
    if neg {
        out.push(b'-');
    }
    if scale == 0 {
        out.extend_from_slice(digits);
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
        write_f64(&mut o, x);
        String::from_utf8(o).unwrap()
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
        assert_eq!(f(1e15), "1E+15");
        assert_eq!(f(123456789012345680.0), "1.2345678901234568E+17");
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
