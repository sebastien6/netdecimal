//! `decimal.ToString(format, provider)`: a line-by-line port of the formatting of .NET (`Number.Formatting.cs`: `NumberToString` for the
//! standard formats C, E, F, G, N, P and R, `NumberToStringFormat` for custom formats), so that the text is the same as the runtime's.

use crate::{Decimal, Error, NumberFormat, Result};

/// The most digits a precision may ask for. .NET accepts up to 999,999,999 and builds a string of that size; a service that formats a
/// text it did not write cannot afford that, so a larger precision is [`Error::Range`] here (a known difference).
const MAX_PRECISION: i32 = 1_000_000;

/// `NumberBuffer`: the digits of the value without leading zeros (trailing zeros kept), and `scale` such that the value is `0.DIGITS x 10^scale`.
struct Num {
    neg: bool,
    digits: Vec<u8>,
    scale: i32,
}

impl Num {
    fn new(d: &Decimal) -> Num {
        let text = if d.m == 0 {
            String::new()
        } else {
            d.m.to_string()
        };
        let len = i32::try_from(text.len()).unwrap_or(0);
        Num {
            neg: d.neg,
            digits: text.into_bytes(),
            scale: len - i32::try_from(d.s).unwrap_or(0),
        }
    }

    /// `dig[i]`, with the terminating zero after the last digit (and beyond it).
    fn at(&self, i: i64) -> u8 {
        usize::try_from(i)
            .ok()
            .and_then(|i| self.digits.get(i))
            .copied()
            .unwrap_or(0)
    }

    /// `RoundNumber(number, pos, isCorrectlyRounded: false)`: half away from zero on the digits.
    fn round(&mut self, pos: i64) {
        let mut i: i64 = 0;
        while i < pos && self.at(i) != 0 {
            i += 1;
        }
        if i == pos && self.at(i) >= b'5' {
            while i > 0 && self.at(i - 1) == b'9' {
                i -= 1;
            }
            if i > 0 {
                self.digits[usize::try_from(i - 1).unwrap_or(0)] += 1;
            } else {
                self.scale += 1;
                self.digits.clear();
                self.digits.push(b'1');
                i = 1;
            }
        } else {
            while i > 0 && self.at(i - 1) == b'0' {
                i -= 1;
            }
        }
        if i == 0 {
            self.neg = false;
            self.scale = 0;
        }
        self.digits.truncate(usize::try_from(i).unwrap_or(0));
    }
}

const POS_CURRENCY: [&str; 4] = ["$#", "#$", "$ #", "# $"];
const NEG_CURRENCY: [&str; 17] = [
    "($#)", "-$#", "$-#", "$#-", "(#$)", "-#$", "#-$", "#$-", "-# $", "-$ #", "# $-", "$ #-",
    "$ -#", "#- $", "($ #)", "(# $)", "$- #",
];
const POS_PERCENT: [&str; 4] = ["# %", "#%", "%#", "% #"];
const NEG_PERCENT: [&str; 12] = [
    "-# %", "-#%", "-%#", "%-#", "%#-", "#-%", "#%-", "-% #", "# %-", "% #-", "% -#", "#- %",
];
const NEG_NUMBER: [&str; 5] = ["(#)", "-#", "- #", "#-", "# -"];

/// `FormatFixed`: the integral digits (grouped by 3 when `group` is given) and `n_max` decimals.
fn fixed(out: &mut String, num: &Num, mut n_max: i64, group: Option<&str>, decimal: &str) {
    let mut dig_pos = i64::from(num.scale);
    let mut cur: i64 = 0;
    if dig_pos > 0 {
        if let Some(sep) = group {
            let dig_len = i64::try_from(num.digits.len()).unwrap_or(0);
            let dig_start = dig_pos.min(dig_len);
            let mut buf = Vec::new();
            let mut count = 0;
            for i in (0..dig_pos).rev() {
                buf.push(if i < dig_start {
                    num.at(i) as char
                } else {
                    '0'
                });
                count += 1;
                if count == 3 && i != 0 {
                    buf.extend(sep.chars().rev());
                    count = 0;
                }
            }
            out.extend(buf.iter().rev());
            cur = dig_start;
        } else {
            loop {
                let c = num.at(cur);
                out.push(if c == 0 { '0' } else { c as char });
                if c != 0 {
                    cur += 1;
                }
                dig_pos -= 1;
                if dig_pos <= 0 {
                    break;
                }
            }
        }
    } else {
        out.push('0');
    }
    if n_max > 0 {
        out.push_str(decimal);
        if dig_pos < 0 {
            let zeros = (-dig_pos).min(n_max);
            for _ in 0..zeros {
                out.push('0');
            }
            n_max -= zeros;
        }
        while n_max > 0 {
            let c = num.at(cur);
            out.push(if c == 0 { '0' } else { c as char });
            if c != 0 {
                cur += 1;
            }
            n_max -= 1;
        }
    }
}

fn pattern(out: &mut String, text: &str, mut each: impl FnMut(&mut String, char)) {
    for ch in text.chars() {
        each(out, ch);
    }
}

fn currency(out: &mut String, num: &Num, n_max: i64, f: &NumberFormat) {
    let p = if num.neg {
        NEG_CURRENCY[usize::from(f.currency_negative_pattern).min(16)]
    } else {
        POS_CURRENCY[usize::from(f.currency_positive_pattern).min(3)]
    };
    pattern(out, p, |out, ch| match ch {
        '#' => fixed(out, num, n_max, Some(f.currency_group), f.currency_decimal),
        '-' => out.push_str(f.negative_sign),
        '$' => out.push_str(f.currency_symbol),
        c => out.push(c),
    });
}

fn number(out: &mut String, num: &Num, n_max: i64, f: &NumberFormat) {
    let p = if num.neg {
        NEG_NUMBER[usize::from(f.number_negative_pattern).min(4)]
    } else {
        "#"
    };
    pattern(out, p, |out, ch| match ch {
        '#' => fixed(out, num, n_max, Some(f.number_group), f.number_decimal),
        '-' => out.push_str(f.negative_sign),
        c => out.push(c),
    });
}

fn percent(out: &mut String, num: &Num, n_max: i64, f: &NumberFormat) {
    let p = if num.neg {
        NEG_PERCENT[usize::from(f.percent_negative_pattern).min(11)]
    } else {
        POS_PERCENT[usize::from(f.percent_positive_pattern).min(3)]
    };
    pattern(out, p, |out, ch| match ch {
        '#' => fixed(out, num, n_max, Some(f.number_group), f.number_decimal),
        '-' => out.push_str(f.negative_sign),
        '%' => out.push_str(f.percent_symbol),
        c => out.push(c),
    });
}

/// `FormatExponent`.
fn exponent(
    out: &mut String,
    f: &NumberFormat,
    value: i64,
    exp_char: char,
    min_digits: usize,
    positive_sign: bool,
) {
    out.push(exp_char);
    if value < 0 {
        out.push_str(f.negative_sign);
    } else if positive_sign {
        out.push_str(f.positive_sign);
    }
    out.push_str(&format!(
        "{:0width$}",
        value.unsigned_abs(),
        width = min_digits
    ));
}

fn scientific(out: &mut String, num: &Num, mut n_max: i64, f: &NumberFormat, exp_char: char) {
    let mut cur = 0;
    let c = num.at(cur);
    out.push(if c == 0 { '0' } else { c as char });
    if c != 0 {
        cur += 1;
    }
    if n_max != 1 {
        out.push_str(f.number_decimal);
    }
    n_max -= 1;
    while n_max > 0 {
        let c = num.at(cur);
        out.push(if c == 0 { '0' } else { c as char });
        if c != 0 {
            cur += 1;
        }
        n_max -= 1;
    }
    let e = if num.at(0) == 0 {
        0
    } else {
        i64::from(num.scale) - 1
    };
    exponent(out, f, e, exp_char, 3, true);
}

fn general(
    out: &mut String,
    num: &Num,
    n_max: i64,
    f: &NumberFormat,
    exp_char: char,
    suppress_scientific: bool,
) {
    let mut dig_pos = i64::from(num.scale);
    let mut sci = false;
    if !suppress_scientific && (dig_pos > n_max || dig_pos < -3) {
        dig_pos = 1;
        sci = true;
    }
    let mut cur = 0;
    if dig_pos > 0 {
        loop {
            let c = num.at(cur);
            out.push(if c == 0 { '0' } else { c as char });
            if c != 0 {
                cur += 1;
            }
            dig_pos -= 1;
            if dig_pos <= 0 {
                break;
            }
        }
    } else {
        out.push('0');
    }
    if num.at(cur) != 0 || dig_pos < 0 {
        out.push_str(f.number_decimal);
        while dig_pos < 0 {
            out.push('0');
            dig_pos += 1;
        }
        while num.at(cur) != 0 {
            out.push(num.at(cur) as char);
            cur += 1;
        }
    }
    if sci {
        exponent(out, f, i64::from(num.scale) - 1, exp_char, 2, true);
    }
}

/// `ParseFormatSpecifier`: the letter and the precision (`-1` when none), or `'\0'` for a custom format. Before .NET 6 a precision has at
/// most two significant digits (`"F100"` is a custom format there); from .NET 6 it can have up to nine.
fn specifier(format: &[char], dotnet: u32) -> Result<(char, i64)> {
    let mut c = '\0';
    if let Some(&first) = format.first() {
        c = first;
        if c.is_ascii_alphabetic() {
            let mut n: i64 = 0;
            let mut i = 1;
            while i < format.len() && format[i].is_ascii_digit() && (dotnet >= 6 || n < 10) {
                if n >= 100_000_000 {
                    return Err(Error::Format);
                }
                n = n * 10 + i64::from(format[i] as u8 - b'0');
                i += 1;
            }
            if i >= format.len() || format[i] == '\0' {
                return Ok((c, if i == 1 { -1 } else { n }));
            }
        }
    }
    Ok((
        if format.is_empty() || c == '\0' {
            'G'
        } else {
            '\0'
        },
        -1,
    ))
}

/// `NumberToString`: a standard format.
fn standard(
    num: &mut Num,
    fmt: char,
    digits: i64,
    f: &NumberFormat,
    dotnet: u32,
) -> Result<String> {
    if !matches!(fmt.to_ascii_lowercase(), 'c' | 'e' | 'f' | 'g' | 'n' | 'p')
        && !(fmt.eq_ignore_ascii_case(&'r') && dotnet >= 7)
    {
        return Err(Error::Format);
    }
    if digits > i64::from(MAX_PRECISION) {
        return Err(Error::Range);
    }
    let mut out = String::new();
    let mut n_max = digits;
    match fmt {
        'C' | 'c' => {
            if n_max < 0 {
                n_max = i64::from(f.currency_decimal_digits);
            }
            num.round(i64::from(num.scale) + n_max);
            currency(&mut out, num, n_max, f);
        }
        'F' | 'f' => {
            if n_max < 0 {
                n_max = i64::from(f.number_decimal_digits);
            }
            num.round(i64::from(num.scale) + n_max);
            if num.neg {
                out.push_str(f.negative_sign);
            }
            fixed(&mut out, num, n_max, None, f.number_decimal);
        }
        'N' | 'n' => {
            if n_max < 0 {
                n_max = i64::from(f.number_decimal_digits);
            }
            num.round(i64::from(num.scale) + n_max);
            number(&mut out, num, n_max, f);
        }
        'E' | 'e' => {
            if n_max < 0 {
                n_max = 6;
            }
            n_max += 1;
            num.round(n_max);
            if num.neg {
                out.push_str(f.negative_sign);
            }
            scientific(&mut out, num, n_max, f, fmt);
        }
        'R' | 'r' if dotnet < 7 => return Err(Error::Format),
        'G' | 'g' | 'R' | 'r' => {
            let exp_char = if fmt.is_ascii_uppercase() { 'E' } else { 'e' };
            let mut no_rounding = false;
            let mut skip_sign = false;
            if n_max < 1 {
                if n_max == -1 {
                    no_rounding = true;
                    skip_sign = num.at(0) == 0;
                } else {
                    n_max = i64::try_from(num.digits.len()).unwrap_or(0);
                }
            }
            if !no_rounding {
                num.round(n_max);
            }
            if !skip_sign && num.neg {
                out.push_str(f.negative_sign);
            }
            general(&mut out, num, n_max, f, exp_char, no_rounding);
        }
        'P' | 'p' => {
            if n_max < 0 {
                n_max = i64::from(f.percent_decimal_digits);
            }
            num.scale += 2;
            num.round(i64::from(num.scale) + n_max);
            percent(&mut out, num, n_max, f);
        }
        _ => return Err(Error::Format),
    }
    Ok(out)
}

fn find_section(format: &[char], mut section: i32) -> usize {
    if section == 0 {
        return 0;
    }
    let mut src = 0;
    loop {
        if src >= format.len() {
            return 0;
        }
        let ch = format[src];
        src += 1;
        match ch {
            '\'' | '"' => {
                while src < format.len() && format[src] != '\0' {
                    let c = format[src];
                    src += 1;
                    if c == ch {
                        break;
                    }
                }
            }
            '\\' => {
                if src < format.len() && format[src] != '\0' {
                    src += 1;
                }
            }
            ';' => {
                section -= 1;
                if section != 0 {
                    continue;
                }
                if src < format.len() && format[src] != '\0' && format[src] != ';' {
                    return src;
                }
                return 0;
            }
            '\0' => return 0,
            _ => {}
        }
    }
}

/// `NumberToStringFormat`: a custom format.
#[allow(clippy::too_many_lines, clippy::cognitive_complexity)]
fn custom(num: &mut Num, format: &[char], f: &NumberFormat) -> String {
    let at = |i: usize| -> char { format.get(i).copied().unwrap_or('\0') };
    let mut out = String::new();
    let mut section = find_section(
        format,
        if num.at(0) == 0 {
            2
        } else if num.neg {
            1
        } else {
            0
        },
    );
    let mut digit_count: i64;
    let mut decimal_pos: i64;
    let mut first_digit: i64;
    let mut last_digit: i64;
    let mut sci: bool;
    let mut thousand_pos: i64;
    let mut thousand_count: i64 = 0;
    let mut thousand_seps: bool;
    let mut scale_adjust: i64;
    loop {
        digit_count = 0;
        decimal_pos = -1;
        first_digit = 0x7FFF_FFFF;
        last_digit = 0;
        sci = false;
        thousand_pos = -1;
        thousand_seps = false;
        scale_adjust = 0;
        let mut src = section;
        while src < format.len() {
            let ch = format[src];
            src += 1;
            if ch == '\0' || ch == ';' {
                break;
            }
            match ch {
                '#' => digit_count += 1,
                '0' => {
                    if first_digit == 0x7FFF_FFFF {
                        first_digit = digit_count;
                    }
                    digit_count += 1;
                    last_digit = digit_count;
                }
                '.' => {
                    if decimal_pos < 0 {
                        decimal_pos = digit_count;
                    }
                }
                ',' => {
                    if digit_count > 0 && decimal_pos < 0 {
                        if thousand_pos >= 0 {
                            if thousand_pos == digit_count {
                                thousand_count += 1;
                                continue;
                            }
                            thousand_seps = true;
                        }
                        thousand_pos = digit_count;
                        thousand_count = 1;
                    }
                }
                '%' => scale_adjust += 2,
                '\u{2030}' => scale_adjust += 3,
                '\'' | '"' => {
                    while src < format.len() && format[src] != '\0' {
                        let c = format[src];
                        src += 1;
                        if c == ch {
                            break;
                        }
                    }
                }
                '\\' => {
                    if src < format.len() && format[src] != '\0' {
                        src += 1;
                    }
                }
                'E' | 'e'
                    if (src < format.len() && at(src) == '0')
                        || (src + 1 < format.len()
                            && (at(src) == '+' || at(src) == '-')
                            && at(src + 1) == '0') =>
                {
                    src += 1;
                    while src < format.len() && at(src) == '0' {
                        src += 1;
                    }
                    sci = true;
                }
                _ => {}
            }
        }
        if decimal_pos < 0 {
            decimal_pos = digit_count;
        }
        if thousand_pos >= 0 {
            if thousand_pos == decimal_pos {
                scale_adjust -= thousand_count * 3;
            } else {
                thousand_seps = true;
            }
        }
        if num.at(0) != 0 {
            num.scale += i32::try_from(scale_adjust).unwrap_or(0);
            let pos = if sci {
                digit_count
            } else {
                i64::from(num.scale) + digit_count - decimal_pos
            };
            num.round(pos);
            if num.at(0) == 0 {
                let s = find_section(format, 2);
                if s != section {
                    section = s;
                    continue;
                }
            }
        } else {
            num.neg = false;
            num.scale = 0;
        }
        break;
    }

    first_digit = if first_digit < decimal_pos {
        decimal_pos - first_digit
    } else {
        0
    };
    last_digit = if last_digit > decimal_pos {
        decimal_pos - last_digit
    } else {
        0
    };
    let mut dig_pos: i64;
    let mut adjust: i64;
    if sci {
        dig_pos = decimal_pos;
        adjust = 0;
    } else {
        dig_pos = if i64::from(num.scale) > decimal_pos {
            i64::from(num.scale)
        } else {
            decimal_pos
        };
        adjust = i64::from(num.scale) - decimal_pos;
    }
    let mut src = section;
    let mut sep_pos: Vec<i64> = Vec::new();
    if thousand_seps && !f.number_group.is_empty() {
        // the positions after which a group separator goes (all the cultures of the table group by 3)
        let total = dig_pos + if adjust < 0 { adjust } else { 0 };
        let num_digits = first_digit.max(total);
        let mut group_total: i64 = 3;
        while num_digits > group_total {
            sep_pos.push(group_total);
            group_total += 3;
        }
    }
    // `thousandsSepCtr` counts down the entries of `sep_pos` that are left
    let mut ctr: i64 = i64::try_from(sep_pos.len()).unwrap_or(0) - 1;

    if num.neg && section == 0 && num.scale != 0 {
        out.push_str(f.negative_sign);
    }
    let mut decimal_written = false;
    let mut cur: i64 = 0;
    while src < format.len() {
        let mut ch = format[src];
        src += 1;
        if ch == '\0' || ch == ';' {
            break;
        }
        if adjust > 0 && matches!(ch, '#' | '0' | '.') {
            while adjust > 0 {
                let c = num.at(cur);
                out.push(if c == 0 { '0' } else { c as char });
                if c != 0 {
                    cur += 1;
                }
                if thousand_seps
                    && dig_pos > 1
                    && ctr >= 0
                    && dig_pos == sep_pos[usize::try_from(ctr).unwrap_or(0)] + 1
                {
                    out.push_str(f.number_group);
                    ctr -= 1;
                }
                dig_pos -= 1;
                adjust -= 1;
            }
        }
        match ch {
            '#' | '0' => {
                if adjust < 0 {
                    adjust += 1;
                    ch = if dig_pos <= first_digit { '0' } else { '\0' };
                } else {
                    let c = num.at(cur);
                    ch = if c != 0 {
                        cur += 1;
                        c as char
                    } else if dig_pos > last_digit {
                        '0'
                    } else {
                        '\0'
                    };
                }
                if ch != '\0' {
                    out.push(ch);
                    if thousand_seps
                        && dig_pos > 1
                        && ctr >= 0
                        && dig_pos == sep_pos[usize::try_from(ctr).unwrap_or(0)] + 1
                    {
                        out.push_str(f.number_group);
                        ctr -= 1;
                    }
                }
                dig_pos -= 1;
            }
            '.' => {
                if dig_pos != 0 || decimal_written {
                    continue;
                }
                if last_digit < 0 || (decimal_pos < digit_count && num.at(cur) != 0) {
                    out.push_str(f.number_decimal);
                    decimal_written = true;
                }
            }
            '\u{2030}' => out.push_str(f.per_mille_symbol),
            '%' => out.push_str(f.percent_symbol),
            ',' => {}
            '\'' | '"' => {
                while src < format.len() && format[src] != '\0' && format[src] != ch {
                    out.push(format[src]);
                    src += 1;
                }
                if src < format.len() && format[src] != '\0' {
                    src += 1;
                }
            }
            '\\' => {
                if src < format.len() && format[src] != '\0' {
                    out.push(format[src]);
                    src += 1;
                }
            }
            'E' | 'e' => {
                if sci {
                    let mut positive_sign = false;
                    let mut i = 0;
                    if src < format.len() && at(src) == '0' {
                        i += 1;
                    } else if src + 1 < format.len() && at(src) == '+' && at(src + 1) == '0' {
                        positive_sign = true;
                    } else if src + 1 < format.len() && at(src) == '-' && at(src + 1) == '0' {
                    } else {
                        out.push(ch);
                        continue;
                    }
                    loop {
                        src += 1;
                        if src < format.len() && at(src) == '0' {
                            i += 1;
                        } else {
                            break;
                        }
                    }
                    if i > 10 {
                        i = 10;
                    }
                    let exp = if num.at(0) == 0 {
                        0
                    } else {
                        i64::from(num.scale) - decimal_pos
                    };
                    exponent(&mut out, f, exp, ch, i, positive_sign);
                    sci = false;
                } else {
                    out.push(ch);
                    if src < format.len() {
                        if at(src) == '+' || at(src) == '-' {
                            out.push(at(src));
                            src += 1;
                        }
                        while src < format.len() && at(src) == '0' {
                            out.push('0');
                            src += 1;
                        }
                    }
                }
            }
            c => out.push(c),
        }
    }
    if num.neg && section == 0 && num.scale == 0 && !out.is_empty() {
        out.insert_str(0, f.negative_sign);
    }
    out
}

impl Decimal {
    /// `decimal.ToString(format, provider)`: `format` is a standard format (`C`, `E`, `F`, `G`, `N`, `P` or `R`, with or without a
    /// precision, for example `"N2"`) or a custom format (`"#,##0.00"`, `"0.0%"`, `"0.###E+00"`, with sections `;`), written with the
    /// symbols of `f`. An empty format is `"G"`.
    ///
    /// `dotnet` is the major .NET version to imitate: before 7 `"R"` is a [`Error::Format`] for a decimal, before 6 a precision has at
    /// most two digits (`"F100"` is then a custom format). 7 and later, 9 for the default, agree with each other.
    ///
    /// A precision above 1,000,000 digits is refused ([`Error::Range`]); .NET would build the string.
    ///
    /// # Errors
    ///
    /// [`Error::Format`] for a letter that is not a standard format (`"D"`, `"X"`) followed by digits or nothing, or a precision of
    /// 100,000,000 digits or more; [`Error::Range`] for a precision above 1,000,000.
    pub fn format(&self, format: &str, f: &NumberFormat, dotnet: u32) -> Result<String> {
        let chars: Vec<char> = format.chars().collect();
        let (fmt, digits) = specifier(&chars, dotnet)?;
        let mut num = Num::new(self);
        if fmt == '\0' {
            Ok(custom(&mut num, &chars, f))
        } else {
            standard(&mut num, fmt, digits, f, dotnet)
        }
    }
}
