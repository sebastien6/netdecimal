"""NetDecimal: System.Decimal semantics on top of ``decimal.Decimal``.

A .NET decimal is a 96-bit integer with a scale from 0 to 28. Python's ``Decimal`` has no such limits and rounds to a number of
significant digits, so every result is computed exactly and then fitted to the .NET representation: the scale is capped at 28, the
integer must fit in 96 bits (overflow raises ``OverflowError``) and a result that needs rounding is rounded half to even.
Floats are refused: build values from text or integers.
"""

from __future__ import annotations

import enum
import math
import struct
from collections.abc import Iterable
from decimal import (
    ROUND_CEILING,
    ROUND_DOWN,
    ROUND_FLOOR,
    ROUND_HALF_EVEN,
    ROUND_HALF_UP,
    Decimal,
    InvalidOperation,
    localcontext,
)
from typing import Union

from ._format import CULTURES as _FORMAT_CULTURES
from ._format import FormatError, format_decimal

_LIMIT = 2**96
_TWO_POW_64 = 1.8446744073709552e19  # 2**64 as the .NET runtime holds it
_POWERS_OF_TEN = [float(f"1e{n}") for n in range(29)]
_PREC = 200
_ONE = Decimal(1)

Operand = Union["NetDecimal", Decimal, int, str]


class MidpointRounding(enum.Enum):
    """The modes of ``Math.Round`` (.NET Core 3.0 and later): ToEven (the .NET default), AwayFromZero and the directed ones."""

    TO_EVEN = "even"
    AWAY_FROM_ZERO = "away"
    TO_ZERO = "zero"
    TO_NEGATIVE_INFINITY = "down"
    TO_POSITIVE_INFINITY = "up"


_ROUNDINGS = {
    MidpointRounding.TO_EVEN: ROUND_HALF_EVEN,
    MidpointRounding.AWAY_FROM_ZERO: ROUND_HALF_UP,
    MidpointRounding.TO_ZERO: ROUND_DOWN,
    MidpointRounding.TO_NEGATIVE_INFINITY: ROUND_FLOOR,
    MidpointRounding.TO_POSITIVE_INFINITY: ROUND_CEILING,
}


class NumberStyles(enum.IntFlag):
    """``System.Globalization.NumberStyles`` (the values of .NET). ``ALLOW_HEX_SPECIFIER`` is refused for a decimal."""

    NONE = 0
    ALLOW_LEADING_WHITE = 0x1
    ALLOW_TRAILING_WHITE = 0x2
    ALLOW_LEADING_SIGN = 0x4
    ALLOW_TRAILING_SIGN = 0x8
    ALLOW_PARENTHESES = 0x10
    ALLOW_DECIMAL_POINT = 0x20
    ALLOW_THOUSANDS = 0x40
    ALLOW_EXPONENT = 0x80
    ALLOW_CURRENCY_SYMBOL = 0x100
    ALLOW_HEX_SPECIFIER = 0x200
    INTEGER = 0x7
    NUMBER = 0x6F
    FLOAT = 0xA7
    CURRENCY = 0x17F
    ANY = 0x1FF


# The invariant culture and 8 common ones as ICU 74 (CLDR 44) writes them, as .NET 5 to 11 report them on Linux:
# name -> (currency symbol, decimal separator, group separator). The machine's own culture is never read.
_CULTURES = {
    "": ("\u00a4", ".", ","),
    "en-us": ("$", ".", ","),
    "en-gb": ("\u00a3", ".", ","),
    "fr-fr": ("\u20ac", ",", "\u202f"),
    "de-de": ("\u20ac", ",", "."),
    "es-es": ("\u20ac", ",", "."),
    "it-it": ("\u20ac", ",", "."),
    "pt-br": ("R$", ",", "."),
    "ja-jp": ("\uffe5", ".", ","),
}
_STATE_SIGN, _STATE_PARENS, _STATE_DIGITS, _STATE_NON_ZERO, _STATE_DECIMAL, _STATE_CURRENCY = 0x1, 0x2, 0x4, 0x8, 0x10, 0x20


def _same_space(c: str, v: str) -> bool:
    return c in " \u00a0\u202f" and v in " \u00a0\u202f"


def _match_chars(text: str, p: int, value: str, modern: bool = False) -> int | None:
    """``MatchChars``: the position after ``value`` if it is at ``p``.

    Before .NET 11 a space in the text also matches U+00A0 and U+202F in ``value``; from .NET 11 (``modern``) a space, U+00A0 and
    U+202F are the same character on both sides.
    """
    if not value:
        return None
    for k, v in enumerate(value):
        c = text[p + k] if p + k < len(text) else "\0"
        if c != v and not (_same_space(c, v) if modern else (v in "\u00a0\u202f" and c == " ")):
            return None
    return p + len(value)


def _scan_number(text: str, styles: int, culture: tuple[str, str, str], modern: bool = False) -> tuple[bool, str, int] | None:
    """``Number.TryStringToNumber`` of .NET for a decimal: ``(negative, significant digits, scale)`` or ``None``.

    The value is ``0.DIGITS x 10**scale``; trailing zeros of the digits are kept (they give the scale of the result).
    """
    n = len(text)

    def at(i: int) -> str:
        return text[i] if i < n else "\0"

    def _mc(p: int, value: str) -> int | None:
        return _match_chars(text, p, value, modern)

    symbol, dec_sep, group_sep = culture
    number_dec, number_group = dec_sep, group_sep  # the currency and number separators of every culture of the table are the same
    currency: str | None = symbol if styles & NumberStyles.ALLOW_CURRENCY_SYMBOL else None
    parsing_currency = currency is not None
    state, neg, p = 0, False, 0
    ch = at(p)
    while True:
        # White space is eaten unless a sign was found that no currency symbol follows:
        # "-Kr 1231.47" is legal, "- 1231.47" is not.
        if (
            ch not in _WHITE
            or not styles & NumberStyles.ALLOW_LEADING_WHITE
            or (state & _STATE_SIGN and not state & _STATE_CURRENCY)
        ):
            nxt = None
            if styles & NumberStyles.ALLOW_LEADING_SIGN and not state & _STATE_SIGN:
                nxt = _mc(p, "+")
                if nxt is None:
                    nxt = _mc(p, "-")
                    neg = neg or nxt is not None
            cur = _mc(p, currency) if currency is not None else None
            if nxt is not None:
                state |= _STATE_SIGN
                p = nxt - 1
            elif ch == "(" and styles & NumberStyles.ALLOW_PARENTHESES and not state & _STATE_SIGN:
                state |= _STATE_SIGN | _STATE_PARENS
                neg = True
            elif cur is not None:
                state |= _STATE_CURRENCY
                currency = None
                p = cur - 1
            else:
                break
        p += 1
        ch = at(p)
    digits: list[str] = []
    scale = 0
    while True:
        if "0" <= ch <= "9":
            state |= _STATE_DIGITS
            if ch != "0" or state & _STATE_NON_ZERO:
                digits.append(ch)
                if not state & _STATE_DECIMAL:
                    scale += 1
                state |= _STATE_NON_ZERO
            elif state & _STATE_DECIMAL:
                scale -= 1
        else:
            nxt = None
            if styles & NumberStyles.ALLOW_DECIMAL_POINT and not state & _STATE_DECIMAL:
                nxt = _mc(p, dec_sep)
                if nxt is None and parsing_currency and not state & _STATE_CURRENCY:
                    nxt = _mc(p, number_dec)
                if nxt is not None:
                    state |= _STATE_DECIMAL
                    p = nxt - 1
            if nxt is None and styles & NumberStyles.ALLOW_THOUSANDS and state & _STATE_DIGITS and not state & _STATE_DECIMAL:
                nxt = _mc(p, group_sep)
                if nxt is None and parsing_currency and not state & _STATE_CURRENCY:
                    nxt = _mc(p, number_group)
                if nxt is not None:
                    p = nxt - 1
            if nxt is None:
                break
        p += 1
        ch = at(p)
    if not state & _STATE_DIGITS:
        return None
    if ch in "Ee" and ch != "\0" and styles & NumberStyles.ALLOW_EXPONENT:
        temp = p
        p += 1
        ch = at(p)
        neg_exp = False
        if (m := _mc(p, "+")) is not None:
            p, ch = m, at(m)
        elif (m := _mc(p, "-")) is not None:
            p, ch, neg_exp = m, at(m), True
        if "0" <= ch <= "9":
            exp = 0
            while True:
                exp = exp * 10 + (ord(ch) - 48)
                p += 1
                ch = at(p)
                if exp > 1000:
                    exp = 9999
                    while "0" <= ch <= "9":
                        p += 1
                        ch = at(p)
                if not "0" <= ch <= "9":
                    break
            scale += -exp if neg_exp else exp
        else:
            p = temp
            ch = at(p)
    while True:
        if ch not in _WHITE or not styles & NumberStyles.ALLOW_TRAILING_WHITE:
            nxt = None
            if styles & NumberStyles.ALLOW_TRAILING_SIGN and not state & _STATE_SIGN:
                nxt = _mc(p, "+")
                if nxt is None:
                    nxt = _mc(p, "-")
                    neg = neg or nxt is not None
            cur = _mc(p, currency) if currency is not None else None
            if nxt is not None:
                state |= _STATE_SIGN
                p = nxt - 1
            elif ch == ")" and state & _STATE_PARENS:
                state &= ~_STATE_PARENS
            elif cur is not None:
                currency = None
                p = cur - 1
            else:
                break
        p += 1
        ch = at(p)
    if state & _STATE_PARENS or text[min(p, n) :].strip("\0"):
        return None
    return neg, "".join(digits), scale


def _parse_settings(styles: int, culture: str, dotnet: int = 9) -> tuple[int, tuple[str, str, str]]:
    """The styles and the culture of a parse: ``ValueError`` for flags a decimal cannot use or a culture not in the table."""
    if isinstance(dotnet, bool) or not isinstance(dotnet, int) or dotnet < 1:
        raise ValueError("dotnet is a major version number (4 for .NET Framework, 6, 8, 9, 10...)")
    if isinstance(styles, bool) or not isinstance(styles, int):
        raise TypeError(f"styles must be NumberStyles or an int, not {type(styles).__name__}")
    if not isinstance(culture, str):
        raise TypeError(f"culture must be a str, not {type(culture).__name__}")
    if styles < 0 or styles & ~0x1FF:
        raise ValueError("styles must be NumberStyles flags a decimal can use (not AllowHexSpecifier, no other bit)")
    found = _CULTURES.get(culture.lower())
    if found is None:
        raise ValueError(f'unknown culture {culture!r}: "" (invariant), en-US, en-GB, fr-FR, de-DE, es-ES, it-IT, pt-BR or ja-JP')
    return styles, found


def _scale(d: Decimal) -> int:
    return max(-d.as_tuple().exponent, 0)  # type: ignore[operator]


def _unscaled(d: Decimal) -> int:
    return int("".join(map(str, d.as_tuple().digits)) or "0")


def _fit(d: Decimal) -> Decimal:
    """Fit an exact value to the .NET representation (96-bit integer, scale 0 to 28)."""
    with localcontext() as ctx:
        ctx.prec = _PREC
        scale = -d.as_tuple().exponent  # type: ignore[operator]
        if scale < 0:
            d = d.quantize(_ONE)
            scale = 0
        if d == 0:
            return Decimal(0).scaleb(-min(scale, 28)) if scale else Decimal(0)
        target = min(scale, 28)
        while True:
            q = d.quantize(_ONE.scaleb(-target), rounding=ROUND_HALF_EVEN) if target < scale else d
            if _unscaled(q) < _LIMIT:
                return q
            if target == 0:
                raise OverflowError("Value was either too large or too small for a Decimal.")
            target -= 1


def _make(neg: bool, m: int, scale: int) -> Decimal:
    """The Decimal ``m * 10**-scale`` (exact, whatever the context)."""
    return Decimal((1 if neg and m else 0, tuple(map(int, str(m))), -scale))


def _fit_int(neg: bool, u: int, s: int, sticky: bool) -> Decimal:
    """Fit ``u * 10**-s`` (plus a tiny positive remainder when ``sticky``) to 96 bits and scale 0 to 28, half to even."""
    target = min(s, 28)
    while True:
        m = u
        if target < s:
            p = 10 ** (s - target)
            m, r = divmod(u, p)
            if 2 * r > p or (2 * r == p and (sticky or m & 1)):
                m += 1
        if m < _LIMIT:
            return _make(neg, m, target)
        if target == 0:
            raise OverflowError("Value was either too large or too small for a Decimal.")
        target -= 1


def _mul_zero_scale(ma: int, sa: int, mb: int, sb: int) -> int:
    """The scale .NET gives a zero product, which depends on which of its two multiplication paths ran."""
    if ma < 2**32 and mb < 2**32:
        total = sa + sb
        return total if total <= 28 else 28 if total <= 47 else 0
    return 0 if ma == 0 or mb == 0 else 28


def _to_decimal(value: Operand) -> Decimal:
    if isinstance(value, NetDecimal):
        return value._d
    if isinstance(value, (bool, float)):
        raise TypeError("build a NetDecimal from text or an integer, never from a float")
    if isinstance(value, int):
        return _fit(Decimal(value))
    if isinstance(value, (str, Decimal)):
        with localcontext() as ctx:
            ctx.prec = _PREC
            try:
                d = Decimal(value.strip() if isinstance(value, str) else value)
            except InvalidOperation as exc:
                raise ValueError(f"not a valid decimal: {value!r}") from exc
            if not d.is_finite():
                raise ValueError(f"not a finite decimal: {value!r}")
            return _fit(d)
    raise TypeError(f"cannot build a NetDecimal from {type(value).__name__}")


_WHITE = " \t\n\v\f\r"


def _dotnet_number(text: str) -> str | None:
    """The text as ``decimal.TryParse(text, NumberStyles.Number, invariant)`` reads it: ``[-]digits[.digits]``, or ``None``.

    White space (space and U+0009 to U+000D) around the number, one sign before or after it (no space after a leading sign), a
    point, and commas between the digits before the point; no exponent, currency or parentheses, ASCII digits only; trailing
    U+0000 are ignored.
    """
    n, i = len(text), 0
    while i < n and text[i] in _WHITE:
        i += 1
    neg = signed = False
    if i < n and text[i] in "+-":
        neg, signed, i = text[i] == "-", True, i + 1
    whole: list[str] = []
    frac: list[str] = []
    dot = any_digit = False
    while i < n:
        c = text[i]
        if "0" <= c <= "9":
            any_digit = True
            (frac if dot else whole).append(c)
        elif c == "." and not dot:
            dot = True
        elif not (c == "," and any_digit and not dot):
            break
        i += 1
    if not any_digit:
        return None
    while i < n:
        if text[i] in _WHITE:
            i += 1
        elif not signed and text[i] in "+-":
            neg, signed, i = text[i] == "-", True, i + 1
        else:
            break
    if text[i:].strip("\0"):
        return None
    return ("-" if neg else "") + ("".join(whole) or "0") + ("." + "".join(frac) if frac else "")


_DOUBLE_POWERS_10 = tuple(float(f"1e{i}") for i in range(29))  # the double nearest to each power of ten, as the literals of .NET


def _from_double_exact_parts(x: float) -> tuple[bool, int, int]:
    """The sign, the magnitude and the scale of ``(decimal)x`` in .NET 11 and later (the exact value, rounded to fit).

    Args:
        x: The float.

    Returns:
        ``(negative, magnitude, scale)``; ``(False, 0, 0)`` for zero.

    Raises:
        OverflowError: For ``nan``, the infinities and a magnitude of 2**96 or more.
    """
    if not math.isfinite(x):
        raise OverflowError("Value was either too large or too small for a Decimal.")
    num, den = abs(x).as_integer_ratio()  # den is a power of two: the exact decimal has log2(den) decimals
    k = den.bit_length() - 1
    n = num * 5**k  # the exact value is n / 10**k
    limit = 1 << 96
    scale = min(k, 28)
    while True:
        drop = k - scale
        q, r = divmod(n, 10**drop)
        twice = 2 * r
        if twice > 10**drop or (twice == 10**drop and q & 1):
            q += 1
        if q < limit:
            break
        if scale == 0:
            raise OverflowError("Value was either too large or too small for a Decimal.")
        scale -= 1
    if q == 0:
        return (False, 0, 0)
    return (x < 0, q, scale)


def _from_double_parts(x: float, digits: int = 15) -> tuple[bool, int, int]:
    """The sign, magnitude and scale of ``(decimal)x`` in .NET up to .NET 10 (``VarDecFromR8``; ``VarDecFromR4`` with 7 digits).

    Args:
        x: The float.
        digits: The significant digits kept: 15 for a double, 7 for a float32 widened to a double.

    Returns:
        ``(negative, magnitude, scale)``; ``(False, 0, 0)`` for zero.

    Raises:
        OverflowError: For ``nan``, the infinities and a magnitude of 2**96 or more.
    """
    bits = struct.unpack("<Q", struct.pack("<d", x))[0]
    exp = ((bits >> 52) & 0x7FF) - 1022
    if exp < -94:
        return (False, 0, 0)  # too small for one unit of 1e-28 (also 0, -0 and the subnormals)
    if exp > 96:
        raise OverflowError("Value was either too large or too small for a Decimal.")  # nan and the infinities too
    neg = x < 0
    dbl = abs(x)
    power = (digits - 1) - ((exp * 19728) >> 16)  # 15 digits: between -14 and 43
    if power >= 0:
        power = min(power, 28)
        dbl *= _DOUBLE_POWERS_10[power]
    elif power != -1 or dbl >= 10.0**digits:
        dbl /= _DOUBLE_POWERS_10[-power]
    else:
        power = 0
    if dbl < 10.0 ** (digits - 1) and power < 28:
        dbl *= 10.0
        power += 1
    mant = round(dbl)  # half to even, as Math.Round
    if mant == 0:
        return (False, 0, 0)
    if power < 0:
        return (neg, mant * 10 ** (-power), 0)
    lmax = min(power, digits - 1)
    for step, den in ((8, 100_000_000), (4, 10_000), (2, 100), (1, 10)):
        if lmax >= step and mant % den == 0:
            mant //= den
            power -= step
            lmax -= step
    return (neg, mant, power)


def _nearest_float32(d: Decimal) -> float:
    """The float32 nearest to ``d`` (one rounding, half to even), as a float; ``d`` is a finite decimal."""
    if not d:
        return 0.0
    num, den = abs(d).as_integer_ratio()
    shift = 24 - (num.bit_length() - den.bit_length())  # puts the quotient near 2**23 .. 2**25
    while True:
        q, r = divmod(num << shift, den) if shift >= 0 else divmod(num, den << -shift)
        if q >= 1 << 24:
            shift -= 1
        elif q < 1 << 23:
            shift += 1
        else:
            break
    twice, base = 2 * r, (den if shift >= 0 else den << -shift)
    if twice > base or (twice == base and q & 1):
        q += 1
    value = math.ldexp(q, -shift)
    return -value if d < 0 else value


def _i32(x: int) -> int:
    """The signed 32-bit integer with the same low 32 bits as ``x``."""
    x &= 0xFFFFFFFF
    return x - 0x100000000 if x >= 0x80000000 else x


def _int32(x: object) -> int:
    """``x`` as an int of the signed 32-bit range (a bool is an int, a float is refused)."""
    if not isinstance(x, int):
        raise TypeError(f"expected an int, not {type(x).__name__}")
    if not -0x80000000 <= x <= 0x7FFFFFFF:
        raise OverflowError("Python int too large to convert to C int")
    return int(x)


def _from_words(lo: int, mid: int, hi: int, negative: bool, scale: int) -> NetDecimal:
    """The value of three signed 32-bit words (read as unsigned), a sign and a scale."""
    mant = (lo & 0xFFFFFFFF) | (mid & 0xFFFFFFFF) << 32 | (hi & 0xFFFFFFFF) << 64
    digits = tuple(int(c) for c in str(mant))
    return NetDecimal(Decimal((1 if negative and mant else 0, digits, -scale)))


class NetDecimal:
    """An immutable decimal that behaves like .NET ``System.Decimal``."""

    __slots__ = ("_d",)
    _d: Decimal

    def __init__(self, value: Operand = 0) -> None:
        object.__setattr__(self, "_d", _to_decimal(value))

    def __setattr__(self, name: str, value: object) -> None:  # immutable
        raise AttributeError("NetDecimal is immutable")

    @staticmethod
    def from_double(value: float | int, *, dotnet: int = 9) -> NetDecimal:
        """The ``(decimal)double`` cast of .NET up to .NET 10: the float rounded to 15 significant digits (half to even).

        ``from_double(0.1)`` is ``0.1`` and ``from_double(1 / 3)`` is ``0.333333333333333``. A float of 15 digits or more before
        the point gets zeros after them (``1234567890123456789.0`` gives ``1234567890123460000``); a magnitude below about
        ``1e-28`` gives zero. This is the one sanctioned way to turn a float into a ``NetDecimal`` (the constructor and the
        operators still refuse floats). An ``int`` is first converted to a float, as ``(decimal)(double)i`` does.

        ``dotnet`` is the major version of the .NET runtime to imitate (9 by default, which also covers .NET Framework and
        every .NET Core and .NET version up to 10). From 11 on the cast is exact, rounded half to even to 28 decimals and 96 bits:
        ``from_double(0.1, dotnet=11)`` is ``0.1000000000000000055511151231``.

        Args:
            value: A float, or an int (converted to a float first). A bool is refused.
            dotnet: Major version of the .NET runtime to imitate: below 11 the 15-digit cast, from 11 the exact one.

        Returns:
            The value, with the scale .NET gives it.

        Raises:
            TypeError: When ``value`` is not a float or an int, or ``dotnet`` is not an int.
            ValueError: When ``dotnet`` is below 1.
            OverflowError: For ``nan``, the infinities and a magnitude of 2**96 or more.
        """
        if isinstance(value, bool) or not isinstance(value, (float, int)):
            raise TypeError(f"from_double needs a float or an int, not {type(value).__name__}")
        if not isinstance(dotnet, int):
            raise TypeError(f"dotnet must be an int, not {type(dotnet).__name__}")
        if dotnet < 1:
            raise ValueError("dotnet is a major version number (4 for .NET Framework, 6, 8, 9, 10...)")
        try:
            x = float(value)
        except OverflowError:
            raise OverflowError("Value was either too large or too small for a Decimal.") from None
        neg, mant, scale = (_from_double_exact_parts if dotnet >= 11 else _from_double_parts)(x)
        digits = tuple(int(c) for c in str(mant))
        return NetDecimal(Decimal((1 if neg and mant else 0, digits, -scale)))

    @staticmethod
    def from_single(value: float | int, *, dotnet: int = 9) -> NetDecimal:
        """The ``(decimal)float`` cast of .NET up to .NET 10: the float32 value rounded to 7 significant digits (half to even).

        ``from_single(0.1)`` is ``0.1`` (a Python float is first narrowed to 32 bits, as ``(float)x`` does) and
        ``from_single(16777216)`` is ``16777220``. ``dotnet`` is the major version of the .NET runtime to imitate (9 by default,
        which also covers .NET Framework and every .NET Core and .NET version up to 10); from 11 on the cast is exact:
        ``from_single(0.1, dotnet=11)`` is ``0.100000001490116119384765625``.

        Args:
            value: A float (narrowed to 32 bits first), or an int. A bool is refused.
            dotnet: Major version of the .NET runtime to imitate: below 11 the 7-digit cast, from 11 the exact one.

        Returns:
            The value, with the scale .NET gives it.

        Raises:
            TypeError: When ``value`` is not a float or an int, or ``dotnet`` is not an int.
            ValueError: When ``dotnet`` is below 1.
            OverflowError: For ``nan``, the infinities and a magnitude beyond the float32 range or of 2**96 or more.
        """
        if isinstance(value, bool) or not isinstance(value, (float, int)):
            raise TypeError(f"from_single needs a float or an int, not {type(value).__name__}")
        if not isinstance(dotnet, int):
            raise TypeError(f"dotnet must be an int, not {type(dotnet).__name__}")
        if dotnet < 1:
            raise ValueError("dotnet is a major version number (4 for .NET Framework, 6, 8, 9, 10...)")
        try:
            x = float(value)
            if math.isfinite(x):
                x = struct.unpack("<f", struct.pack("<f", x))[0]  # (float)x: rounds to 32 bits
        except OverflowError:  # an int too big for a float, or a float beyond the float32 range
            raise OverflowError("Value was either too large or too small for a Decimal.") from None
        neg, mant, scale = _from_double_exact_parts(x) if dotnet >= 11 else _from_double_parts(x, 7)
        digits = tuple(int(c) for c in str(mant))
        return NetDecimal(Decimal((1 if neg and mant else 0, digits, -scale)))

    # -- information -------------------------------------------------------------------------------------------------------------
    @property
    def scale(self) -> int:
        """Number of digits after the decimal point (0 to 28), as ``decimal.GetBits`` reports it."""
        return _scale(self._d)

    def get_bits(self) -> tuple[int, int, int, int]:
        """``decimal.GetBits``: ``(lo, mid, hi, flags)``, four signed 32-bit integers as .NET returns them.

        The first three are the low, middle and high 32 bits of the magnitude; ``flags`` holds the scale in bits 16 to 23 and the
        sign in bit 31, so it is negative for a negative value. ``NetDecimal("-1.50").get_bits()`` is
        ``(150, 0, 0, -2147352576)``.
        """
        negative, m, scale = self._parts()
        flags = (scale << 16) | (0x80000000 if negative else 0)
        return (_i32(m & 0xFFFFFFFF), _i32((m >> 32) & 0xFFFFFFFF), _i32(m >> 64), _i32(flags))

    @staticmethod
    def from_bits(bits: list[int] | tuple[int, ...]) -> NetDecimal:
        """``new decimal(int[])``: the inverse of ``get_bits``, from a list or tuple of four integers (signed 32-bit).

        The scale is kept as given: ``from_bits((150, 0, 0, 2 << 16))`` is ``1.50``.
        A negative zero loses its sign (this type has none).

        Raises:
            TypeError: When ``bits`` is not a list or a tuple of ints.
            ValueError: For flags that are not valid (a bit set other than the scale in bits 16 to 23 and the sign in bit 31, or a
                scale above 28) or a length other than four.
            OverflowError: For an integer outside the signed 32-bit range.
        """
        if not isinstance(bits, (list, tuple)):
            raise TypeError(f"from_bits needs a list or a tuple of four integers, not {type(bits).__name__}")
        words = [_int32(w) for w in bits]
        if len(words) != 4:
            raise ValueError("bits must hold four integers")
        flags = words[3] & 0xFFFFFFFF
        scale = (flags >> 16) & 0xFF
        if flags & 0x7F00FFFF or scale > 28:
            raise ValueError("Value was invalid.")
        return _from_words(words[0], words[1], words[2], flags >> 31 == 1, scale)

    @staticmethod
    def try_parse(text: str, styles: int = NumberStyles.NUMBER, culture: str = "", *, dotnet: int = 9) -> NetDecimal | None:
        """``decimal.TryParse(text, styles, provider, out d)``: ``None`` where .NET says false.

        ``styles`` are ``NumberStyles`` flags (default ``NUMBER``: white space and one sign (before or after) around the digits, a
        point and group separators, so ``" 1,234.50-"`` is ``-1234.50``; no exponent, currency or parentheses).
        ``dotnet`` is the major .NET version to imitate (default 9, which covers .NET Core 3.1 to 10; from 11 a space, U+00A0 and
        U+202F match each other as separators). ``culture`` names a culture of the table (default ``""``, the invariant culture;
        en-US, en-GB, fr-FR, de-DE, es-ES, it-IT, pt-BR and ja-JP as ICU 74 writes them). More than 28 decimals are rounded half
        to even. ``None`` too for a value that does not fit.

        Raises:
            TypeError: When ``text`` is not a str.
            ValueError: For styles a decimal cannot use (.NET: ``ArgumentException``) or a culture not in the table.
        """
        if not isinstance(text, str):
            raise TypeError(f"try_parse needs a str, not {type(text).__name__}")
        flags, fmt = _parse_settings(styles, culture, dotnet)
        try:
            return NetDecimal._parse_scanned(text, flags, fmt, dotnet >= 11)
        except (ValueError, OverflowError):
            return None

    @staticmethod
    def parse(text: str, styles: int = NumberStyles.NUMBER, culture: str = "", *, dotnet: int = 9) -> NetDecimal:
        """``decimal.Parse(text, styles, provider)``: like ``try_parse`` but raises where ``try_parse`` gives ``None``.

        Raises:
            TypeError: When ``text`` is not a str.
            ValueError: For a text that is no number in those styles, styles a decimal cannot use or a culture not in the table.
            OverflowError: For a value that does not fit in 96 bits.
        """
        if not isinstance(text, str):
            raise TypeError(f"parse needs a str, not {type(text).__name__}")
        flags, fmt = _parse_settings(styles, culture, dotnet)
        return NetDecimal._parse_scanned(text, flags, fmt, dotnet >= 11)

    @staticmethod
    def _parse_scanned(text: str, flags: int, fmt: tuple[str, str, str], modern: bool) -> NetDecimal:
        scanned = _scan_number(text, flags, fmt, modern)
        if scanned is None:
            raise ValueError(f"not a valid decimal: {text!r}")
        neg, digits, scale = scanned
        if not digits:  # zeros keep the scale they were written with, up to 28; the sign is not kept
            return NetDecimal("0." + "0" * min(max(-scale, 0), 28) if scale < 0 else "0")
        if scale > 40:  # 10**40 and more cannot fit; the constructor is not asked to build a huge power of ten
            raise OverflowError("Value was either too large or too small for a Decimal.")
        if scale < -40:  # under 1e-40 rounds to zero at the largest scale
            return NetDecimal("0." + "0" * 28)
        return NetDecimal(f"{'-' if neg else ''}{digits}e{scale - len(digits)}")

    @staticmethod
    def from_parts(lo: int, mid: int, hi: int, is_negative: bool, scale: int) -> NetDecimal:
        """``new decimal(lo, mid, hi, isNegative, scale)``: the magnitude as three signed 32-bit integers.

        ``-1`` is ``0xFFFFFFFF``.

        A zero never keeps a sign here, so ``from_parts(0, 0, 0, True, 2)`` is ``0.00``.

        Raises:
            TypeError: When an argument is not an int (``is_negative``: a bool).
            ValueError: When ``scale`` is not from 0 to 28.
            OverflowError: For an integer outside the signed 32-bit range.
        """
        lo, mid, hi = _int32(lo), _int32(mid), _int32(hi)
        if not isinstance(is_negative, bool):
            raise TypeError(f"is_negative must be a bool, not {type(is_negative).__name__}")
        if isinstance(scale, bool) or not isinstance(scale, int):
            raise TypeError(f"scale must be an int, not {type(scale).__name__}")
        if not 0 <= scale <= 28:
            raise ValueError("Scale must be between 0 and 28.")
        return _from_words(lo, mid, hi, is_negative, scale)

    def to_decimal(self) -> Decimal:
        """The value as a Python ``Decimal`` (the scale is kept)."""
        return self._d

    def to_string(self, format: str = "G", culture: str = "", *, dotnet: int = 9) -> str:
        """``decimal.ToString(format, provider)``.

        ``format`` is a standard format (``"N2"``, ``"C"``, ``"P1"``, ``"E3"``, ``"F0"``, ``"G"``, ``"R"``) or a custom one
        (``"#,##0.00"``, ``"0.0%"``, ``"0.###E+00"``), written with the symbols of ``culture`` (a culture of the table, the
        invariant culture by default). ``dotnet`` is the major .NET version to imitate: before 7 ``"R"`` is refused for a decimal,
        before 6 a precision has at most two digits (``"F100"`` is then a custom format); 7 and later (9 by default) agree.

        Raises:
            ValueError: For a format .NET refuses (``"D"``, ``"X"``), a precision above 1,000,000 digits, or an unknown culture.
        """
        if not isinstance(format, str):
            raise TypeError(f"format must be a str, not {type(format).__name__}")
        _, _ = _parse_settings(0, culture, dotnet)
        found = _FORMAT_CULTURES[culture.lower()]
        sign, digits, exponent = self._d.as_tuple()
        mantissa = int("".join(map(str, digits)) or "0")
        scale = -exponent if isinstance(exponent, int) and exponent < 0 else 0
        if isinstance(exponent, int) and exponent > 0:
            mantissa *= 10**exponent
        try:
            return format_decimal(bool(sign) and mantissa != 0, mantissa, scale, format, found, dotnet)
        except OverflowError:
            raise ValueError("the precision of a format is at most 1,000,000 digits") from None
        except FormatError:
            raise ValueError(f"bad format string {format!r}") from None

    def __str__(self) -> str:
        s = format(self._d, "f")
        return s[1:] if s.startswith("-") and self._d == 0 else s  # .NET has no negative zero in its text

    def __repr__(self) -> str:
        return f"NetDecimal('{self}')"

    def __hash__(self) -> int:
        return hash(self._d)

    def __bool__(self) -> bool:
        return self._d != 0

    # -- sign, predicates, min and max (Math.Sign, decimal.IsInteger, Math.Min, ...) ---------------------------------------------
    def sign(self) -> int:
        """``Math.Sign``: -1, 0 or 1."""
        return (self._d > 0) - (self._d < 0)

    def is_integer(self) -> bool:
        """``decimal.IsInteger``: no fractional part (``1.00`` is an integer)."""
        return self._d == self._d.to_integral_value()

    def is_negative(self) -> bool:
        """``decimal.IsNegative``: below zero. A zero has no sign here; .NET says ``True`` for its ``-0m``."""
        return self._d < 0

    def is_positive(self) -> bool:
        """``decimal.IsPositive``: zero or above (``True`` for zero, as .NET)."""
        return self._d >= 0

    def is_even_integer(self) -> bool:
        """``decimal.IsEvenInteger``: an integer divisible by 2; zero is even."""
        return self.is_integer() and int(self._d) % 2 == 0

    def is_odd_integer(self) -> bool:
        """``decimal.IsOddInteger``: an integer that is not divisible by 2."""
        return self.is_integer() and int(self._d) % 2 == 1

    def is_canonical(self) -> bool:
        """``decimal.IsCanonical``: ``True`` at scale 0 and when the last digit is not 0 (``1.0`` is not canonical)."""
        return _scale(self._d) == 0 or self._d.as_tuple().digits[-1] != 0

    @staticmethod
    def min(a: Operand, b: Operand) -> NetDecimal:
        """``Math.Min``: the smaller value; ``b`` when they are equal (so ``min(1.0, 1.00)`` is ``1.00``)."""
        x, y = NetDecimal(a), NetDecimal(b)
        return x if x._d < y._d else y

    @staticmethod
    def max(a: Operand, b: Operand) -> NetDecimal:
        """``Math.Max``: the larger value; ``a`` when they are equal."""
        x, y = NetDecimal(a), NetDecimal(b)
        return x if x._d >= y._d else y

    @staticmethod
    def min_magnitude(a: Operand, b: Operand) -> NetDecimal:
        """``decimal.MinMagnitude``: the value closer to zero; on a tie ``a`` when it is negative, else ``b``."""
        x, y = NetDecimal(a), NetDecimal(b)
        ax, ay = x._d.copy_abs(), y._d.copy_abs()
        return x if ax < ay or (ax == ay and x._d < 0) else y

    @staticmethod
    def max_magnitude(a: Operand, b: Operand) -> NetDecimal:
        """``decimal.MaxMagnitude``: the value farther from zero; on a tie ``a`` unless it is negative."""
        x, y = NetDecimal(a), NetDecimal(b)
        ax, ay = x._d.copy_abs(), y._d.copy_abs()
        return x if ax > ay or (ax == ay and x._d >= 0) else y

    def clamp(self, low: Operand, high: Operand) -> NetDecimal:
        """``Math.Clamp``: this value limited to ``low..high`` (a bound is returned when the value is beyond it).

        Raises:
            ValueError: When ``low`` is above ``high``.
        """
        lo, hi = NetDecimal(low), NetDecimal(high)
        if lo._d > hi._d:
            raise ValueError("the lower bound is greater than the upper bound")
        return lo if self._d < lo._d else hi if self._d > hi._d else self

    def copy_sign(self, sign: Operand) -> NetDecimal:
        """``decimal.CopySign``: this magnitude with the sign of ``sign`` (a zero counts as positive: no negative zero here)."""
        return self if (self._d < 0) == (NetDecimal(sign)._d < 0) else -self

    # -- comparison (by value, scale ignored, as .NET) ---------------------------------------------------------------------------
    def _cmp(self, other: object) -> Decimal | None:
        try:
            return _to_decimal(other)  # type: ignore[arg-type]
        except (TypeError, ValueError, OverflowError):
            return None

    def __eq__(self, other: object) -> bool:
        o = self._cmp(other)
        return NotImplemented if o is None else self._d == o

    def __lt__(self, other: Operand) -> bool:
        o = self._cmp(other)
        return NotImplemented if o is None else self._d < o

    def __le__(self, other: Operand) -> bool:
        o = self._cmp(other)
        return NotImplemented if o is None else self._d <= o

    def __gt__(self, other: Operand) -> bool:
        o = self._cmp(other)
        return NotImplemented if o is None else self._d > o

    def __ge__(self, other: Operand) -> bool:
        o = self._cmp(other)
        return NotImplemented if o is None else self._d >= o

    # -- arithmetic --------------------------------------------------------------------------------------------------------------
    @classmethod
    def _of(cls, d: Decimal) -> NetDecimal:
        n = object.__new__(cls)
        object.__setattr__(n, "_d", d)
        return n

    def __neg__(self) -> NetDecimal:
        return self._of(self._d.copy_negate() if self._d != 0 else self._d)  # copy_*: no rounding to the context precision

    def __pos__(self) -> NetDecimal:
        return self

    def __abs__(self) -> NetDecimal:
        return self._of(self._d.copy_abs())

    def __add__(self, other: Operand) -> NetDecimal:
        with localcontext() as ctx:
            ctx.prec = _PREC
            return self._of(_fit(self._d + _to_decimal(other)))

    def __radd__(self, other: Operand) -> NetDecimal:
        return NetDecimal(other) + self

    def __sub__(self, other: Operand) -> NetDecimal:
        with localcontext() as ctx:
            ctx.prec = _PREC
            return self._of(_fit(self._d - _to_decimal(other)))

    def __rsub__(self, other: Operand) -> NetDecimal:
        return NetDecimal(other) - self

    def __mul__(self, other: Operand) -> NetDecimal:
        with localcontext() as ctx:
            ctx.prec = _PREC
            b = _to_decimal(other)
            r = _fit(self._d * b)
            if r == 0:
                r = _make(False, 0, _mul_zero_scale(_unscaled(self._d), _scale(self._d), _unscaled(b), _scale(b)))
            return self._of(r)

    def __rmul__(self, other: Operand) -> NetDecimal:
        return NetDecimal(other) * self

    def __truediv__(self, other: Operand) -> NetDecimal:
        b = _to_decimal(other)
        if b == 0:
            raise ZeroDivisionError("Attempted to divide by zero.")
        a = self._d
        ma, sa, mb, sb = _unscaled(a), _scale(a), _unscaled(b), _scale(b)
        pref_exact = max(sa - sb, 0)
        if ma == 0:
            return self._of(_make(False, 0, pref_exact))
        e = max(30 + sb - sa, 0)  # quotient scale sa - sb + e >= 30
        sq = sa + e - sb
        q, r = divmod(ma * 10**e, mb)
        d = _fit_int(a.is_signed() != b.is_signed(), q, sq, r != 0)
        m, ds = _unscaled(d), _scale(d)
        # .NET strips the trailing zeros of a quotient, down to the preferred scale (only when nothing was dropped)
        pref = pref_exact if r == 0 and (sq == ds or q % 10 ** (sq - ds) == 0) else 0
        while ds > pref and m % 10 == 0:
            m //= 10
            ds -= 1
        return self._of(_make(d.is_signed(), m, ds))

    def __rtruediv__(self, other: Operand) -> NetDecimal:
        return NetDecimal(other) / self

    def __mod__(self, other: Operand) -> NetDecimal:
        b = _to_decimal(other)
        if b == 0:
            raise ZeroDivisionError("Attempted to divide by zero.")
        if self._d.copy_abs() < b.copy_abs():  # copy_abs: abs() would round to the context precision
            return self
        with localcontext() as ctx:
            ctx.prec = _PREC
            return self._of(_fit(self._d % b))

    def __rmod__(self, other: Operand) -> NetDecimal:
        return NetDecimal(other) % self

    # -- rounding (System.Math / System.Decimal) --------------------------------------------------------------------------------
    def round(self, decimals: int = 0, mode: MidpointRounding = MidpointRounding.TO_EVEN) -> NetDecimal:
        """``Math.Round(value, decimals, mode)``: decimals from 0 to 28; no digits are added when decimals >= scale."""
        if not 0 <= decimals <= 28:
            raise ValueError("decimals must be between 0 and 28")
        if decimals >= self.scale:
            return self
        rounding = _ROUNDINGS[mode]
        with localcontext() as ctx:
            ctx.prec = _PREC
            return self._of(self._d.quantize(_ONE.scaleb(-decimals), rounding=rounding))

    def _integral(self, rounding: str) -> NetDecimal:
        with localcontext() as ctx:
            ctx.prec = _PREC
            return self._of(self._d.quantize(_ONE, rounding=rounding))

    def truncate(self) -> NetDecimal:
        """``Math.Truncate``."""
        return self._integral(ROUND_DOWN)

    def floor(self) -> NetDecimal:
        """``Math.Floor``."""
        return self._integral(ROUND_FLOOR)

    def ceiling(self) -> NetDecimal:
        """``Math.Ceiling``."""
        return self._integral(ROUND_CEILING)

    # -- conversions out of the value ------------------------------------------------------------------------------------------
    def _parts(self) -> tuple[bool, int, int]:
        """(negative, mantissa, scale): the value is ``(-1)**negative * mantissa / 10**scale``."""
        sign, digits, exponent = self._d.as_tuple()
        mantissa = int("".join(map(str, digits)) or "0")
        scale = _scale(self._d)
        if isinstance(exponent, int) and exponent > 0:
            mantissa *= 10**exponent
        return bool(sign) and mantissa != 0, mantissa, scale

    def _integer(self, low: int, high: int, what: str) -> int:
        """The value truncated towards zero, or ``OverflowError`` outside ``low`` to ``high`` (``OverflowException`` in .NET)."""
        negative, mantissa, scale = self._parts()
        magnitude: int = mantissa // 10**scale
        value = -magnitude if negative else magnitude
        if not low <= value <= high:
            raise OverflowError(f"Value was either too large or too small for {what}.")
        return value

    def to_byte(self) -> int:
        """``decimal.ToByte``: the value truncated towards zero; ``OverflowError`` outside 0 to 255."""
        return self._integer(0, 2**8 - 1, "an unsigned byte")

    def to_sbyte(self) -> int:
        """``decimal.ToSByte``: the value truncated towards zero; ``OverflowError`` outside -128 to 127."""
        return self._integer(-(2**7), 2**7 - 1, "a signed byte")

    def to_int16(self) -> int:
        """``decimal.ToInt16``: the value truncated towards zero; ``OverflowError`` outside the range of a 16-bit integer."""
        return self._integer(-(2**15), 2**15 - 1, "an Int16")

    def to_uint16(self) -> int:
        """``decimal.ToUInt16``: the value truncated towards zero; ``OverflowError`` outside 0 to 65535."""
        return self._integer(0, 2**16 - 1, "a UInt16")

    def to_int32(self) -> int:
        """``decimal.ToInt32``: the value truncated towards zero; ``OverflowError`` outside the range of a 32-bit integer."""
        return self._integer(-(2**31), 2**31 - 1, "an Int32")

    def to_uint32(self) -> int:
        """``decimal.ToUInt32``: the value truncated towards zero; ``OverflowError`` outside 0 to 4294967295."""
        return self._integer(0, 2**32 - 1, "a UInt32")

    def to_int64(self) -> int:
        """``decimal.ToInt64``: the value truncated towards zero; ``OverflowError`` outside the range of a 64-bit integer."""
        return self._integer(-(2**63), 2**63 - 1, "an Int64")

    def to_uint64(self) -> int:
        """``decimal.ToUInt64``: the value truncated towards zero; ``OverflowError`` outside 0 to 2**64 - 1."""
        return self._integer(0, 2**64 - 1, "a UInt64")

    def to_double(self, *, dotnet: int = 9) -> float:
        """``decimal.ToDouble``. ``dotnet`` is the major .NET version to imitate (9 by default, which covers .NET Core 3.1 to 10).

        Below 11 the value is ``(low 64 bits + high 32 bits * 2**64) / 10**scale`` computed in double, as .NET does, so it is
        not always the nearest double; from 11 on it is the nearest double.
        """
        if dotnet < 1:
            raise ValueError("dotnet is a major version number (4 for .NET Framework, 6, 8, 9, 10...)")
        if dotnet >= 11:
            return float(self._d)
        negative, mantissa, scale = self._parts()
        value = (float(mantissa & (2**64 - 1)) + float(mantissa >> 64) * _TWO_POW_64) / _POWERS_OF_TEN[scale]
        return -value if negative else value

    def to_single(self, *, dotnet: int = 9) -> float:
        """``decimal.ToSingle``, as a float holding a 32-bit value.

        Up to .NET 10 this is ``to_double`` narrowed to 32 bits (two roundings). From .NET 11 (``dotnet=11``) it is the float32
        nearest to the value, rounded once, half to even.
        """
        if dotnet >= 11:
            return _nearest_float32(self._d)
        return float(struct.unpack("<f", struct.pack("<f", self.to_double(dotnet=dotnet)))[0])

    def __int__(self) -> int:
        """The integral part as an ``int``, truncated towards zero (``int(d)``)."""
        negative, mantissa, scale = self._parts()
        magnitude: int = mantissa // 10**scale
        return -magnitude if negative else magnitude

    def __float__(self) -> float:
        """``to_double`` (``float(d)``)."""
        return self.to_double()


MAX_VALUE = NetDecimal("79228162514264337593543950335")
MIN_VALUE = NetDecimal("-79228162514264337593543950335")


def total(values: Iterable[Operand]) -> NetDecimal:
    """Sum a sequence left to right, fitting every partial sum as .NET does (``Enumerable.Sum``); an empty sequence gives 0."""
    acc = NetDecimal(0)
    for v in values:
        acc = acc + v
    return acc


def mean(values: Iterable[Operand]) -> NetDecimal:
    """Average of a sequence: the sum divided by the number of items (``Enumerable.Average``).

    Raises:
        ValueError: the sequence is empty.
    """
    acc, n = NetDecimal(0), 0
    for v in values:
        acc = acc + v
        n += 1
    if n == 0:
        raise ValueError("sequence contains no elements")
    return acc / n


def dot(xs: Iterable[Operand], ys: Iterable[Operand]) -> NetDecimal:
    """Dot product of two sequences: the products, each fitted, added left to right.

    Raises:
        ValueError: the sequences have different lengths.
    """
    acc = NetDecimal(0)
    it_y = iter(ys)
    for x in xs:
        try:
            y = next(it_y)
        except StopIteration:
            raise ValueError("sequences have different lengths") from None
        acc = acc + NetDecimal(x) * y
    if next(it_y, None) is not None:
        raise ValueError("sequences have different lengths")
    return acc
