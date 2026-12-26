"""``decimal.ToString(format, provider)`` for the pure-Python backend.

A port of ``crates/netdecimal-core/src/format.rs``, which is a port of ``Number.Formatting.cs`` of .NET (``NumberToString`` for
the standard formats, ``NumberToStringFormat`` for custom ones).
"""

from __future__ import annotations

from typing import NamedTuple

# .NET accepts 999,999,999 and builds the string; a larger precision is refused here (a known difference)
_MAX_PRECISION = 1_000_000


class Culture(NamedTuple):
    """The symbols and patterns of ``NumberFormatInfo`` that the formatting of a decimal reads (ICU 74 / CLDR 44)."""

    currency_symbol: str
    decimal: str
    group: str
    currency_digits: int
    currency_positive: int
    currency_negative: int
    number_digits: int
    percent_digits: int
    percent_positive: int
    percent_negative: int


_EURO = "\u20ac"
CULTURES: dict[str, Culture] = {
    "": Culture("\u00a4", ".", ",", 2, 0, 0, 2, 2, 0, 0),
    "en-us": Culture("$", ".", ",", 2, 0, 1, 3, 3, 1, 1),
    "en-gb": Culture("\u00a3", ".", ",", 2, 0, 1, 3, 3, 1, 1),
    "fr-fr": Culture(_EURO, ",", "\u202f", 2, 3, 8, 3, 3, 0, 0),
    "de-de": Culture(_EURO, ",", ".", 2, 3, 8, 3, 3, 0, 0),
    "es-es": Culture(_EURO, ",", ".", 2, 3, 8, 3, 3, 0, 0),
    "it-it": Culture(_EURO, ",", ".", 2, 3, 8, 3, 3, 1, 1),
    "pt-br": Culture("R$", ",", ".", 2, 2, 9, 3, 3, 1, 1),
    "ja-jp": Culture("\uffe5", ".", ",", 0, 0, 1, 3, 3, 1, 1),
}
_PERCENT = "%"
_PER_MILLE = "\u2030"
_NEGATIVE = "-"
_POSITIVE = "+"

_POS_CURRENCY = ["$#", "#$", "$ #", "# $"]
_NEG_CURRENCY = [
    "($#)", "-$#", "$-#", "$#-", "(#$)", "-#$", "#-$", "#$-",
    "-# $", "-$ #", "# $-", "$ #-", "$ -#", "#- $", "($ #)", "(# $)", "$- #",
]  # fmt: skip
_POS_PERCENT = ["# %", "#%", "%#", "% #"]
_NEG_PERCENT = [
    "-# %", "-#%", "-%#", "%-#", "%#-", "#-%", "#%-", "-% #", "# %-", "% #-", "% -#", "#- %",
]  # fmt: skip


class FormatError(ValueError):
    """The format is not one .NET accepts."""


class _Num:
    """``NumberBuffer``: the digits without leading zeros (trailing zeros kept); the value is ``0.DIGITS x 10^scale``."""

    def __init__(self, neg: bool, mantissa: int, scale: int) -> None:
        self.neg = neg
        text = str(mantissa) if mantissa else ""
        self.digits = list(text.encode("ascii"))
        self.scale = len(text) - scale

    def at(self, i: int) -> int:
        return self.digits[i] if 0 <= i < len(self.digits) else 0

    def round(self, pos: int) -> None:
        """``RoundNumber``: half away from zero on the digits."""
        i = 0
        while i < pos and self.at(i) != 0:
            i += 1
        if i == pos and self.at(i) >= 0x35:
            while i > 0 and self.at(i - 1) == 0x39:
                i -= 1
            if i > 0:
                self.digits[i - 1] += 1
            else:
                self.scale += 1
                self.digits = [0x31]
                i = 1
        else:
            while i > 0 and self.at(i - 1) == 0x30:
                i -= 1
        if i == 0:
            self.neg = False
            self.scale = 0
        del self.digits[i:]


def _digit(num: _Num, cur: int) -> tuple[str, int]:
    c = num.at(cur)
    return ("0", cur) if c == 0 else (chr(c), cur + 1)


def _fixed(out: list[str], num: _Num, n_max: int, group: str | None, decimal: str) -> None:
    """``FormatFixed``: the integral digits (grouped by 3 when ``group`` is given) and ``n_max`` decimals."""
    dig_pos = num.scale
    cur = 0
    if dig_pos > 0:
        if group is not None:
            dig_start = min(dig_pos, len(num.digits))
            buf: list[str] = []
            count = 0
            for i in range(dig_pos - 1, -1, -1):
                buf.append(chr(num.at(i)) if i < dig_start else "0")
                count += 1
                if count == 3 and i != 0:
                    buf.append(group[::-1])
                    count = 0
            out.append("".join(reversed(buf)))
            cur = dig_start
        else:
            while True:
                ch, cur = _digit(num, cur)
                out.append(ch)
                dig_pos -= 1
                if dig_pos <= 0:
                    break
    else:
        out.append("0")
    if n_max > 0:
        out.append(decimal)
        if dig_pos < 0:
            zeros = min(-dig_pos, n_max)
            out.append("0" * zeros)
            n_max -= zeros
        while n_max > 0:
            ch, cur = _digit(num, cur)
            out.append(ch)
            n_max -= 1


def _with_number(pattern: str, number: str, extra: dict[str, str]) -> str:
    return "".join(number if ch == "#" else extra.get(ch, ch) for ch in pattern)


def _exponent(out: list[str], value: int, exp_char: str, min_digits: int, positive_sign: bool) -> None:
    out.append(exp_char)
    if value < 0:
        out.append(_NEGATIVE)
    elif positive_sign:
        out.append(_POSITIVE)
    out.append(str(abs(value)).rjust(min_digits, "0"))


def _scientific(out: list[str], num: _Num, n_max: int, c: Culture, exp_char: str) -> None:
    ch, cur = _digit(num, 0)
    out.append(ch)
    if n_max != 1:
        out.append(c.decimal)
    n_max -= 1
    while n_max > 0:
        ch, cur = _digit(num, cur)
        out.append(ch)
        n_max -= 1
    _exponent(out, 0 if num.at(0) == 0 else num.scale - 1, exp_char, 3, True)


def _general(out: list[str], num: _Num, n_max: int, c: Culture, exp_char: str, suppress_scientific: bool) -> None:
    dig_pos = num.scale
    sci = False
    if not suppress_scientific and (dig_pos > n_max or dig_pos < -3):
        dig_pos = 1
        sci = True
    cur = 0
    if dig_pos > 0:
        while True:
            ch, cur = _digit(num, cur)
            out.append(ch)
            dig_pos -= 1
            if dig_pos <= 0:
                break
    else:
        out.append("0")
    if num.at(cur) != 0 or dig_pos < 0:
        out.append(c.decimal)
        while dig_pos < 0:
            out.append("0")
            dig_pos += 1
        while num.at(cur) != 0:
            out.append(chr(num.at(cur)))
            cur += 1
    if sci:
        _exponent(out, num.scale - 1, exp_char, 2, True)


def _specifier(fmt: str, dotnet: int) -> tuple[str, int]:
    r"""``ParseFormatSpecifier``: the letter and the precision (-1 for none), or ``"\0"`` for a custom format."""
    c = "\0"
    if fmt:
        c = fmt[0]
        if "a" <= c <= "z" or "A" <= c <= "Z":
            n = 0
            i = 1
            while i < len(fmt) and "0" <= fmt[i] <= "9" and (dotnet >= 6 or n < 10):
                if n >= 100_000_000:
                    raise FormatError
                n = n * 10 + ord(fmt[i]) - 48
                i += 1
            if i >= len(fmt) or fmt[i] == "\0":
                return c, (-1 if i == 1 else n)
    return ("G" if not fmt or c == "\0" else "\0"), -1


def _standard(num: _Num, letter: str, digits: int, c: Culture, dotnet: int) -> str:
    low = letter.lower()
    if low not in "cefgnp" and not (low == "r" and dotnet >= 7):
        raise FormatError
    if digits > _MAX_PRECISION:
        raise OverflowError  # the caller turns this into the precision error
    out: list[str] = []
    n_max = digits
    if low == "c":
        if n_max < 0:
            n_max = c.currency_digits
        num.round(num.scale + n_max)
        pattern = _NEG_CURRENCY[min(c.currency_negative, 16)] if num.neg else _POS_CURRENCY[min(c.currency_positive, 3)]
        fixed: list[str] = []
        _fixed(fixed, num, n_max, c.group, c.decimal)
        return _with_number(pattern, "".join(fixed), {"-": _NEGATIVE, "$": c.currency_symbol})
    if low == "f":
        if n_max < 0:
            n_max = c.number_digits
        num.round(num.scale + n_max)
        if num.neg:
            out.append(_NEGATIVE)
        _fixed(out, num, n_max, None, c.decimal)
    elif low == "n":
        if n_max < 0:
            n_max = c.number_digits
        num.round(num.scale + n_max)
        fixed = []
        _fixed(fixed, num, n_max, c.group, c.decimal)
        return _with_number("-#" if num.neg else "#", "".join(fixed), {"-": _NEGATIVE})
    elif low == "e":
        if n_max < 0:
            n_max = 6
        n_max += 1
        num.round(n_max)
        if num.neg:
            out.append(_NEGATIVE)
        _scientific(out, num, n_max, c, letter)
    elif low == "g" or (low == "r" and dotnet >= 7):
        exp_char = "E" if letter.isupper() else "e"
        no_rounding = False
        skip_sign = False
        if n_max < 1:
            if n_max == -1:
                no_rounding = True
                skip_sign = num.at(0) == 0
            else:
                n_max = len(num.digits)
        if not no_rounding:
            num.round(n_max)
        if not skip_sign and num.neg:
            out.append(_NEGATIVE)
        _general(out, num, n_max, c, exp_char, no_rounding)
    elif low == "p":
        if n_max < 0:
            n_max = c.percent_digits
        num.scale += 2
        num.round(num.scale + n_max)
        pattern = _NEG_PERCENT[min(c.percent_negative, 11)] if num.neg else _POS_PERCENT[min(c.percent_positive, 3)]
        fixed = []
        _fixed(fixed, num, n_max, c.group, c.decimal)
        return _with_number(pattern, "".join(fixed), {"-": _NEGATIVE, "%": _PERCENT})
    else:
        raise FormatError
    return "".join(out)


def _find_section(fmt: str, section: int) -> int:
    if section == 0:
        return 0
    src = 0
    while True:
        if src >= len(fmt):
            return 0
        ch = fmt[src]
        src += 1
        if ch in "'\"":
            while src < len(fmt) and fmt[src] != "\0":
                c = fmt[src]
                src += 1
                if c == ch:
                    break
        elif ch == "\\":
            if src < len(fmt) and fmt[src] != "\0":
                src += 1
        elif ch == ";":
            section -= 1
            if section != 0:
                continue
            if src < len(fmt) and fmt[src] != "\0" and fmt[src] != ";":
                return src
            return 0
        elif ch == "\0":
            return 0


def _custom(num: _Num, fmt: str, c: Culture) -> str:  # a port of one .NET method
    def at(i: int) -> str:
        return fmt[i] if 0 <= i < len(fmt) else "\0"

    out: list[str] = []
    section = _find_section(fmt, 2 if num.at(0) == 0 else 1 if num.neg else 0)
    thousand_count = 0
    while True:
        digit_count = 0
        decimal_pos = -1
        first_digit = 0x7FFFFFFF
        last_digit = 0
        sci = False
        thousand_pos = -1
        thousand_seps = False
        scale_adjust = 0
        src = section
        while src < len(fmt):
            ch = fmt[src]
            src += 1
            if ch in "\0;":
                break
            if ch == "#":
                digit_count += 1
            elif ch == "0":
                if first_digit == 0x7FFFFFFF:
                    first_digit = digit_count
                digit_count += 1
                last_digit = digit_count
            elif ch == ".":
                if decimal_pos < 0:
                    decimal_pos = digit_count
            elif ch == ",":
                if digit_count > 0 and decimal_pos < 0:
                    if thousand_pos >= 0:
                        if thousand_pos == digit_count:
                            thousand_count += 1
                            continue
                        thousand_seps = True
                    thousand_pos = digit_count
                    thousand_count = 1
            elif ch == "%":
                scale_adjust += 2
            elif ch == "\u2030":
                scale_adjust += 3
            elif ch in "'\"":
                while src < len(fmt) and fmt[src] != "\0":
                    q = fmt[src]
                    src += 1
                    if q == ch:
                        break
            elif ch == "\\":
                if src < len(fmt) and fmt[src] != "\0":
                    src += 1
            elif ch in "Ee" and (
                (src < len(fmt) and at(src) == "0") or (src + 1 < len(fmt) and at(src) in "+-" and at(src + 1) == "0")
            ):
                src += 1
                while src < len(fmt) and at(src) == "0":
                    src += 1
                sci = True
        if decimal_pos < 0:
            decimal_pos = digit_count
        if thousand_pos >= 0:
            if thousand_pos == decimal_pos:
                scale_adjust -= thousand_count * 3
            else:
                thousand_seps = True
        if num.at(0) != 0:
            num.scale += scale_adjust
            num.round(digit_count if sci else num.scale + digit_count - decimal_pos)
            if num.at(0) == 0:
                s = _find_section(fmt, 2)
                if s != section:
                    section = s
                    continue
        else:
            num.neg = False
            num.scale = 0
        break

    first_digit = decimal_pos - first_digit if first_digit < decimal_pos else 0
    last_digit = decimal_pos - last_digit if last_digit > decimal_pos else 0
    if sci:
        dig_pos = decimal_pos
        adjust = 0
    else:
        dig_pos = max(num.scale, decimal_pos)
        adjust = num.scale - decimal_pos
    src = section
    sep_pos: list[int] = []
    if thousand_seps and c.group:
        total = dig_pos + (adjust if adjust < 0 else 0)
        num_digits = max(first_digit, total)
        group_total = 3
        while num_digits > group_total:
            sep_pos.append(group_total)
            group_total += 3
    ctr = len(sep_pos) - 1

    if num.neg and section == 0 and num.scale != 0:
        out.append(_NEGATIVE)
    decimal_written = False
    cur = 0
    while src < len(fmt):
        ch = fmt[src]
        src += 1
        if ch in "\0;":
            break
        if adjust > 0 and ch in "#0.":
            while adjust > 0:
                d, cur = _digit(num, cur)
                out.append(d)
                if thousand_seps and dig_pos > 1 and ctr >= 0 and dig_pos == sep_pos[ctr] + 1:
                    out.append(c.group)
                    ctr -= 1
                dig_pos -= 1
                adjust -= 1
        if ch in "#0":
            if adjust < 0:
                adjust += 1
                ch = "0" if dig_pos <= first_digit else "\0"
            else:
                code = num.at(cur)
                if code != 0:
                    cur += 1
                    ch = chr(code)
                else:
                    ch = "0" if dig_pos > last_digit else "\0"
            if ch != "\0":
                out.append(ch)
                if thousand_seps and dig_pos > 1 and ctr >= 0 and dig_pos == sep_pos[ctr] + 1:
                    out.append(c.group)
                    ctr -= 1
            dig_pos -= 1
        elif ch == ".":
            if dig_pos != 0 or decimal_written:
                continue
            if last_digit < 0 or (decimal_pos < digit_count and num.at(cur) != 0):
                out.append(c.decimal)
                decimal_written = True
        elif ch == "\u2030":
            out.append(_PER_MILLE)
        elif ch == "%":
            out.append(_PERCENT)
        elif ch == ",":
            pass
        elif ch in "'\"":
            while src < len(fmt) and fmt[src] != "\0" and fmt[src] != ch:
                out.append(fmt[src])
                src += 1
            if src < len(fmt) and fmt[src] != "\0":
                src += 1
        elif ch == "\\":
            if src < len(fmt) and fmt[src] != "\0":
                out.append(fmt[src])
                src += 1
        elif ch in "Ee":
            if sci:
                positive_sign = False
                i = 0
                if src < len(fmt) and at(src) == "0":
                    i += 1
                elif src + 1 < len(fmt) and at(src) == "+" and at(src + 1) == "0":
                    positive_sign = True
                elif src + 1 < len(fmt) and at(src) == "-" and at(src + 1) == "0":
                    pass
                else:
                    out.append(ch)
                    continue
                while True:
                    src += 1
                    if src < len(fmt) and at(src) == "0":
                        i += 1
                    else:
                        break
                i = min(i, 10)
                _exponent(out, 0 if num.at(0) == 0 else num.scale - decimal_pos, ch, i, positive_sign)
                sci = False
            else:
                out.append(ch)
                if src < len(fmt):
                    if at(src) in "+-":
                        out.append(at(src))
                        src += 1
                    while src < len(fmt) and at(src) == "0":
                        out.append("0")
                        src += 1
        else:
            out.append(ch)
    text = "".join(out)
    if num.neg and section == 0 and num.scale == 0 and text:
        text = _NEGATIVE + text
    return text


def format_decimal(neg: bool, mantissa: int, scale: int, fmt: str, culture: Culture, dotnet: int) -> str:
    """``decimal.ToString(fmt, culture)`` of ``(-1)^neg x mantissa x 10^-scale``.

    ``FormatError`` (a ``ValueError``) for a format .NET refuses, ``OverflowError`` for a precision above 1,000,000 digits.
    """
    letter, digits = _specifier(fmt, dotnet)
    num = _Num(neg, mantissa, scale)
    if letter == "\0":
        return _custom(num, fmt, culture)
    return _standard(num, letter, digits, culture, dotnet)
