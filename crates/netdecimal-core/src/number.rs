//! `NumberStyles` and the culture data of `decimal.Parse(text, styles, provider)`.
//!
//! [`scan`] is the scanner of .NET's `Number.TryParseNumber` (the same text of rules in .NET Core 3.1 and in .NET 8 and later, checked
//! against both sources and against the running runtimes): it reads the sign, white space, parentheses, currency symbol, digits, group
//! and decimal separators and exponent that the styles allow, and gives back the sign, the digits and the position of the point. The
//! conversion of those digits to a decimal (rounding half to even at 28 decimals, overflow) is done by the caller.
//!
//! Cultures are a fixed snapshot: the separators and symbols of ICU 74 (CLDR 44) as .NET 5 to 11 report them on Linux. The machine's own culture
//! is never read, so the answers do not depend on the ICU, the Windows NLS data or the locale of the server.

/// The flags of `System.Globalization.NumberStyles` that apply to a decimal (`AllowHexSpecifier` is refused).
///
/// The values are those of .NET, so a number written for .NET means the same here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NumberStyles(pub u32);

impl NumberStyles {
    /// No flag: digits only.
    pub const NONE: NumberStyles = NumberStyles(0);
    /// White space before the number.
    pub const ALLOW_LEADING_WHITE: NumberStyles = NumberStyles(0x1);
    /// White space after the number.
    pub const ALLOW_TRAILING_WHITE: NumberStyles = NumberStyles(0x2);
    /// A sign before the number.
    pub const ALLOW_LEADING_SIGN: NumberStyles = NumberStyles(0x4);
    /// A sign after the number.
    pub const ALLOW_TRAILING_SIGN: NumberStyles = NumberStyles(0x8);
    /// Parentheses around the number mean a negative value.
    pub const ALLOW_PARENTHESES: NumberStyles = NumberStyles(0x10);
    /// A decimal point.
    pub const ALLOW_DECIMAL_POINT: NumberStyles = NumberStyles(0x20);
    /// Group separators between the digits before the point.
    pub const ALLOW_THOUSANDS: NumberStyles = NumberStyles(0x40);
    /// An exponent (`e` or `E`).
    pub const ALLOW_EXPONENT: NumberStyles = NumberStyles(0x80);
    /// The currency symbol of the culture.
    pub const ALLOW_CURRENCY_SYMBOL: NumberStyles = NumberStyles(0x100);
    /// `AllowHexSpecifier` of .NET: refused for a decimal.
    pub const ALLOW_HEX_SPECIFIER: NumberStyles = NumberStyles(0x200);
    /// White space around the number and a sign before or after it.
    pub const INTEGER: NumberStyles = NumberStyles(0x7);
    /// `Integer` and a decimal point and group separators (what `decimal.Parse(text)` uses).
    pub const NUMBER: NumberStyles = NumberStyles(0x6F);
    /// `Integer` and a decimal point and an exponent.
    pub const FLOAT: NumberStyles = NumberStyles(0xA7);
    /// `Number` and parentheses and the currency symbol.
    pub const CURRENCY: NumberStyles = NumberStyles(0x17F);
    /// Everything but the hexadecimal specifier.
    pub const ANY: NumberStyles = NumberStyles(0x1FF);

    /// Whether every flag of `other` is set.
    #[must_use]
    pub const fn contains(self, other: NumberStyles) -> bool {
        self.0 & other.0 == other.0
    }

    /// `NumberFormatInfo.ValidateParseStyleFloatingPoint`: a bit that is not a style, or the hexadecimal specifier, is an error.
    #[must_use]
    pub const fn is_valid(self) -> bool {
        self.0 & !0x1FF == 0
    }
}

/// The symbols of a culture that matter to parsing and formatting a decimal (`NumberFormatInfo`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct NumberFormat {
    /// The name of the culture (`""` for the invariant culture).
    pub name: &'static str,
    /// `CurrencySymbol`.
    pub currency_symbol: &'static str,
    /// `CurrencyDecimalSeparator`.
    pub currency_decimal: &'static str,
    /// `CurrencyGroupSeparator`.
    pub currency_group: &'static str,
    /// `NumberDecimalSeparator`.
    pub number_decimal: &'static str,
    /// `NumberGroupSeparator`.
    pub number_group: &'static str,
    /// `PositiveSign`.
    pub positive_sign: &'static str,
    /// `NegativeSign`.
    pub negative_sign: &'static str,
    /// `NumberNegativePattern`: only 2 (`- n`) lets white space follow a leading sign.
    pub number_negative_pattern: u8,
    /// `CurrencyDecimalDigits`.
    pub currency_decimal_digits: u8,
    /// `CurrencyPositivePattern` (0 `$n`, 1 `n$`, 2 `$ n`, 3 `n $`).
    pub currency_positive_pattern: u8,
    /// `CurrencyNegativePattern` (0 to 15, as .NET numbers them).
    pub currency_negative_pattern: u8,
    /// `NumberDecimalDigits`.
    pub number_decimal_digits: u8,
    /// `PercentDecimalDigits`.
    pub percent_decimal_digits: u8,
    /// `PercentPositivePattern` (0 `n %`, 1 `n%`, 2 `%n`, 3 `% n`).
    pub percent_positive_pattern: u8,
    /// `PercentNegativePattern` (0 to 11).
    pub percent_negative_pattern: u8,
    /// `PercentSymbol`.
    pub percent_symbol: &'static str,
    /// `PerMilleSymbol`.
    pub per_mille_symbol: &'static str,
}

/// What differs between the cultures of the table besides the separators (all of them group by 3 and write the percent and number
/// separators alike, which the probe of ICU 74 showed): the digits and the patterns.
struct Patterns {
    currency_digits: u8,
    currency_positive: u8,
    currency_negative: u8,
    number_digits: u8,
    percent_digits: u8,
    percent_positive: u8,
    percent_negative: u8,
}

const fn culture(
    name: &'static str,
    currency_symbol: &'static str,
    decimal: &'static str,
    group: &'static str,
    p: Patterns,
) -> NumberFormat {
    NumberFormat {
        name,
        currency_symbol,
        currency_decimal: decimal,
        currency_group: group,
        number_decimal: decimal,
        number_group: group,
        positive_sign: "+",
        negative_sign: "-",
        number_negative_pattern: 1,
        currency_decimal_digits: p.currency_digits,
        currency_positive_pattern: p.currency_positive,
        currency_negative_pattern: p.currency_negative,
        number_decimal_digits: p.number_digits,
        percent_decimal_digits: p.percent_digits,
        percent_positive_pattern: p.percent_positive,
        percent_negative_pattern: p.percent_negative,
        percent_symbol: "%",
        per_mille_symbol: "\u{2030}",
    }
}

const fn p(cd: u8, cpp: u8, cnp: u8, nd: u8, pd: u8, ppp: u8, pnp: u8) -> Patterns {
    Patterns {
        currency_digits: cd,
        currency_positive: cpp,
        currency_negative: cnp,
        number_digits: nd,
        percent_digits: pd,
        percent_positive: ppp,
        percent_negative: pnp,
    }
}

/// The invariant culture, and 8 common ones as ICU 74 (CLDR 44) writes them, as .NET 5 to 11 report them on Linux.
pub const CULTURES: [NumberFormat; 9] = [
    culture("", "\u{A4}", ".", ",", p(2, 0, 0, 2, 2, 0, 0)),
    culture("en-US", "$", ".", ",", p(2, 0, 1, 3, 3, 1, 1)),
    culture("en-GB", "\u{A3}", ".", ",", p(2, 0, 1, 3, 3, 1, 1)),
    culture("fr-FR", "\u{20AC}", ",", "\u{202F}", p(2, 3, 8, 3, 3, 0, 0)),
    culture("de-DE", "\u{20AC}", ",", ".", p(2, 3, 8, 3, 3, 0, 0)),
    culture("es-ES", "\u{20AC}", ",", ".", p(2, 3, 8, 3, 3, 0, 0)),
    culture("it-IT", "\u{20AC}", ",", ".", p(2, 3, 8, 3, 3, 1, 1)),
    culture("pt-BR", "R$", ",", ".", p(2, 2, 9, 3, 3, 1, 1)),
    culture("ja-JP", "\u{FFE5}", ".", ",", p(0, 0, 1, 3, 3, 1, 1)),
];

impl NumberFormat {
    /// `CultureInfo.InvariantCulture`.
    pub const INVARIANT: NumberFormat = CULTURES[0];

    /// The culture called `name` (`""` is the invariant culture, case does not matter), or `None` when it is not in the table.
    #[must_use]
    pub fn culture(name: &str) -> Option<&'static NumberFormat> {
        CULTURES.iter().find(|c| c.name.eq_ignore_ascii_case(name))
    }
}

/// What the scanner read: the sign, the significant digits (ASCII, no leading zero, trailing zeros kept) and the exponent `scale` of
/// `0.DIGITS x 10^scale` (`NumberBuffer.Scale`). No digit at all is a zero.
pub(crate) struct Scanned {
    pub neg: bool,
    pub digits: Vec<u8>,
    pub scale: i32,
}

const STATE_SIGN: u32 = 0x1;
const STATE_PARENS: u32 = 0x2;
const STATE_DIGITS: u32 = 0x4;
const STATE_NON_ZERO: u32 = 0x8;
const STATE_DECIMAL: u32 = 0x10;
const STATE_CURRENCY: u32 = 0x20;

fn is_white(c: char) -> bool {
    c == ' ' || ('\t'..='\r').contains(&c)
}

/// `MatchChars`: the position after `value` if it is at `p`. Before .NET 11 a space in the text also matches U+00A0 and U+202F in `value`
/// (French and Kazakh groups); from .NET 11 (`modern`) a space, U+00A0 and U+202F are the same character on both sides.
fn match_chars(t: &[char], p: usize, value: &str, modern: bool) -> Option<usize> {
    if value.is_empty() {
        return None;
    }
    let space = |c: char| {
        if matches!(c, '\u{A0}' | '\u{202F}') {
            ' '
        } else {
            c
        }
    };
    let mut q = p;
    for v in value.chars() {
        let c = t.get(q).copied().unwrap_or('\0');
        let same = c == v
            || if modern {
                space(c) == space(v)
            } else {
                (v == '\u{A0}' || v == '\u{202F}') && c == ' '
            };
        if !same {
            return None;
        }
        q += 1;
    }
    Some(q)
}

/// `Number.TryStringToNumber` for a decimal: the scanner, then only NULs may follow. `None` where .NET says the text is not a number.
pub(crate) fn scan(
    text: &str,
    styles: NumberStyles,
    f: &NumberFormat,
    modern: bool,
) -> Option<Scanned> {
    let t: Vec<char> = text.chars().collect();
    let match_chars_m = |t: &[char], p: usize, value: &str| match_chars(t, p, value, modern);
    let at = |p: usize| t.get(p).copied().unwrap_or('\0');
    let (mut dec_sep, mut group_sep) = (f.number_decimal, f.number_group);
    let mut currency: Option<&str> = None;
    let mut parsing_currency = false;
    if styles.contains(NumberStyles::ALLOW_CURRENCY_SYMBOL) {
        currency = Some(f.currency_symbol);
        dec_sep = f.currency_decimal;
        group_sep = f.currency_group;
        parsing_currency = true;
    }
    // The currency separator first and, only while parsing a currency and before its symbol, the number one.
    let separator = |p: usize, state: u32, main: &str, alt: &str| {
        match_chars_m(&t, p, main).or_else(|| {
            if parsing_currency && state & STATE_CURRENCY == 0 {
                match_chars_m(&t, p, alt)
            } else {
                None
            }
        })
    };
    let (mut state, mut neg) = (0u32, false);
    let mut p = 0usize;
    let mut ch = at(p);
    loop {
        // White space is eaten unless a sign was found that no currency symbol follows: "-Kr 1231.47" is legal, "- 1231.47" is not.
        if !is_white(ch)
            || !styles.contains(NumberStyles::ALLOW_LEADING_WHITE)
            || (state & STATE_SIGN != 0
                && state & STATE_CURRENCY == 0
                && f.number_negative_pattern != 2)
        {
            let mut next = None;
            if styles.contains(NumberStyles::ALLOW_LEADING_SIGN) && state & STATE_SIGN == 0 {
                next = match_chars_m(&t, p, f.positive_sign);
                if next.is_none() {
                    next = match_chars_m(&t, p, f.negative_sign);
                    if next.is_some() {
                        neg = true;
                    }
                }
            }
            if let Some(n) = next {
                state |= STATE_SIGN;
                p = n - 1;
            } else if ch == '('
                && styles.contains(NumberStyles::ALLOW_PARENTHESES)
                && state & STATE_SIGN == 0
            {
                state |= STATE_SIGN | STATE_PARENS;
                neg = true;
            } else if let Some(n) = currency.and_then(|c| match_chars_m(&t, p, c)) {
                state |= STATE_CURRENCY;
                currency = None;
                p = n - 1;
            } else {
                break;
            }
        }
        p += 1;
        ch = at(p);
    }

    let mut digits: Vec<u8> = Vec::new();
    let mut scale: i32 = 0;
    loop {
        if ch.is_ascii_digit() {
            state |= STATE_DIGITS;
            if ch != '0' || state & STATE_NON_ZERO != 0 {
                digits.push(ch as u8);
                if state & STATE_DECIMAL == 0 {
                    scale += 1;
                }
                state |= STATE_NON_ZERO;
            } else if state & STATE_DECIMAL != 0 {
                scale -= 1;
            }
        } else if let Some(n) =
            if styles.contains(NumberStyles::ALLOW_DECIMAL_POINT) && state & STATE_DECIMAL == 0 {
                separator(p, state, dec_sep, f.number_decimal)
            } else {
                None
            }
        {
            state |= STATE_DECIMAL;
            p = n - 1;
        } else if let Some(n) = if styles.contains(NumberStyles::ALLOW_THOUSANDS)
            && state & STATE_DIGITS != 0
            && state & STATE_DECIMAL == 0
        {
            separator(p, state, group_sep, f.number_group)
        } else {
            None
        } {
            p = n - 1;
        } else {
            break;
        }
        p += 1;
        ch = at(p);
    }

    if state & STATE_DIGITS == 0 {
        return None;
    }
    if (ch == 'E' || ch == 'e') && styles.contains(NumberStyles::ALLOW_EXPONENT) {
        let temp = p;
        p += 1;
        ch = at(p);
        let mut neg_exp = false;
        if let Some(n) = match_chars_m(&t, p, f.positive_sign) {
            p = n;
            ch = at(p);
        } else if let Some(n) = match_chars_m(&t, p, f.negative_sign) {
            p = n;
            ch = at(p);
            neg_exp = true;
        }
        if ch.is_ascii_digit() {
            let mut exp: i32 = 0;
            loop {
                exp = exp * 10 + (ch as i32 - '0' as i32);
                p += 1;
                ch = at(p);
                if exp > 1000 {
                    exp = 9999;
                    while ch.is_ascii_digit() {
                        p += 1;
                        ch = at(p);
                    }
                }
                if !ch.is_ascii_digit() {
                    break;
                }
            }
            scale += if neg_exp { -exp } else { exp };
        } else {
            p = temp;
            ch = at(p);
        }
    }
    loop {
        if !is_white(ch) || !styles.contains(NumberStyles::ALLOW_TRAILING_WHITE) {
            let mut next = None;
            if styles.contains(NumberStyles::ALLOW_TRAILING_SIGN) && state & STATE_SIGN == 0 {
                next = match_chars_m(&t, p, f.positive_sign);
                if next.is_none() {
                    next = match_chars_m(&t, p, f.negative_sign);
                    if next.is_some() {
                        neg = true;
                    }
                }
            }
            if let Some(n) = next {
                state |= STATE_SIGN;
                p = n - 1;
            } else if ch == ')' && state & STATE_PARENS != 0 {
                state &= !STATE_PARENS;
            } else if let Some(n) = currency.and_then(|c| match_chars_m(&t, p, c)) {
                currency = None;
                p = n - 1;
            } else {
                break;
            }
        }
        p += 1;
        ch = at(p);
    }
    if state & STATE_PARENS != 0 {
        return None;
    }
    // For compatibility .NET allows NULs at the end of the text.
    if t[p.min(t.len())..].iter().any(|&c| c != '\0') {
        return None;
    }
    Some(Scanned { neg, digits, scale })
}
