"""Type stub of the compiled extension ``netdecimal._rs`` (Rust). Same API as :class:`netdecimal._core.NetDecimal`."""

from __future__ import annotations

from collections.abc import Iterable
from decimal import Decimal
from typing import Final, TypeAlias

from ._core import MidpointRounding

Operand: TypeAlias = "NetDecimal | Decimal | int | str"

class NetDecimal:
    """An immutable decimal with the arithmetic of .NET ``System.Decimal`` (96-bit magnitude, scale 0 to 28).

    Build values from text, integers or ``decimal.Decimal``, never from floats (``TypeError``).
    """

    def __init__(self, value: Operand = 0) -> None:
        """Create a value; ``OverflowError`` if it needs more than 96 bits, ``ValueError`` if the text is not a number."""
    @staticmethod
    def from_single(value: float | int, *, dotnet: int = 9) -> NetDecimal:
        """The ``(decimal)float`` cast of .NET up to .NET 10: the float32 value rounded to 7 significant digits (half to even).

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
    @staticmethod
    def from_double(value: float | int, *, dotnet: int = 9) -> NetDecimal:
        """The ``(decimal)double`` cast of .NET up to .NET 10: the float rounded to 15 significant digits (half to even).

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
    @property
    def scale(self) -> int:
        """Number of digits after the decimal point (0 to 28)."""
    def get_bits(self) -> tuple[int, int, int, int]:
        """``decimal.GetBits``: ``(lo, mid, hi, flags)``, four signed 32-bit integers as .NET returns them."""
    @staticmethod
    def from_bits(bits: list[int] | tuple[int, ...]) -> NetDecimal:
        """``new decimal(int[])``: the inverse of ``get_bits`` (``ValueError`` for flags that are not valid)."""
    def to_string(self, format: str = "G", culture: str = "", *, dotnet: int = 9) -> str:
        """``decimal.ToString(format, provider)``: ``ValueError`` for a format .NET refuses or a culture not in the table."""
    @staticmethod
    def try_parse(text: str, styles: int = 111, culture: str = "", *, dotnet: int = 9) -> NetDecimal | None:
        """``decimal.TryParse(text, styles, provider)`` (default ``Number``, invariant): ``None`` where .NET says false."""
    @staticmethod
    def parse(text: str, styles: int = 111, culture: str = "", *, dotnet: int = 9) -> NetDecimal:
        """``decimal.Parse(text, styles, provider)``: ``ValueError`` for no number, ``OverflowError`` if too large."""
    @staticmethod
    def from_parts(lo: int, mid: int, hi: int, is_negative: bool, scale: int) -> NetDecimal:
        """``new decimal(lo, mid, hi, isNegative, scale)`` (``ValueError`` when ``scale`` is not from 0 to 28)."""
    def to_decimal(self) -> Decimal:
        """Return the value as a ``decimal.Decimal`` (the scale is kept)."""
    def __neg__(self) -> NetDecimal: ...
    def __pos__(self) -> NetDecimal: ...
    def __abs__(self) -> NetDecimal: ...
    def __add__(self, other: Operand) -> NetDecimal: ...
    def __radd__(self, other: Operand) -> NetDecimal: ...
    def __sub__(self, other: Operand) -> NetDecimal: ...
    def __rsub__(self, other: Operand) -> NetDecimal: ...
    def __mul__(self, other: Operand) -> NetDecimal: ...
    def __rmul__(self, other: Operand) -> NetDecimal: ...
    def __truediv__(self, other: Operand) -> NetDecimal: ...
    def __rtruediv__(self, other: Operand) -> NetDecimal: ...
    def __mod__(self, other: Operand) -> NetDecimal: ...
    def __rmod__(self, other: Operand) -> NetDecimal: ...
    def __lt__(self, other: Operand) -> bool: ...
    def __le__(self, other: Operand) -> bool: ...
    def __gt__(self, other: Operand) -> bool: ...
    def __ge__(self, other: Operand) -> bool: ...
    def __bool__(self) -> bool: ...
    def __hash__(self) -> int: ...
    def round(self, decimals: int = 0, mode: MidpointRounding = ...) -> NetDecimal:
        """``Math.Round(value, decimals, mode)``; decimals from 0 to 28."""
    def truncate(self) -> NetDecimal:
        """``Math.Truncate``: the integral part."""
    def floor(self) -> NetDecimal:
        """``Math.Floor``."""
    def ceiling(self) -> NetDecimal:
        """``Math.Ceiling``."""
    def sign(self) -> int:
        """``Math.Sign``: -1, 0 or 1."""
    def is_integer(self) -> bool:
        """``decimal.IsInteger``: no fractional part (``1.00`` is an integer)."""
    def is_negative(self) -> bool:
        """``decimal.IsNegative``: below zero (zero has no sign here; .NET says ``True`` for its ``-0m``)."""
    def is_positive(self) -> bool:
        """``decimal.IsPositive``: zero or above (``True`` for zero, as .NET)."""
    def is_even_integer(self) -> bool:
        """``decimal.IsEvenInteger``: an integer divisible by 2; zero is even."""
    def is_odd_integer(self) -> bool:
        """``decimal.IsOddInteger``: an integer that is not divisible by 2."""
    def is_canonical(self) -> bool:
        """``decimal.IsCanonical``: ``True`` at scale 0 and when the last digit is not 0."""
    @staticmethod
    def min(a: Operand, b: Operand) -> NetDecimal:
        """``Math.Min``: the smaller value (``b`` when equal)."""
    @staticmethod
    def max(a: Operand, b: Operand) -> NetDecimal:
        """``Math.Max``: the larger value (``a`` when equal)."""
    @staticmethod
    def min_magnitude(a: Operand, b: Operand) -> NetDecimal:
        """``decimal.MinMagnitude``: the value closer to zero."""
    @staticmethod
    def max_magnitude(a: Operand, b: Operand) -> NetDecimal:
        """``decimal.MaxMagnitude``: the value farther from zero."""
    def clamp(self, low: Operand, high: Operand) -> NetDecimal:
        """``Math.Clamp``; ``ValueError`` when ``low`` is above ``high``."""
    def copy_sign(self, sign: Operand) -> NetDecimal:
        """``decimal.CopySign``: this magnitude with the sign of ``sign`` (a zero counts as positive)."""
    def to_byte(self) -> int:
        """``decimal.ToByte``: truncated towards zero; ``OverflowError`` outside 0 to 255."""
    def to_sbyte(self) -> int:
        """``decimal.ToSByte``: truncated towards zero; ``OverflowError`` outside -128 to 127."""
    def to_int16(self) -> int:
        """``decimal.ToInt16``: truncated towards zero; ``OverflowError`` outside the range."""
    def to_uint16(self) -> int:
        """``decimal.ToUInt16``: truncated towards zero; ``OverflowError`` outside the range."""
    def to_int32(self) -> int:
        """``decimal.ToInt32``: truncated towards zero; ``OverflowError`` outside the range."""
    def to_uint32(self) -> int:
        """``decimal.ToUInt32``: truncated towards zero; ``OverflowError`` outside the range."""
    def to_int64(self) -> int:
        """``decimal.ToInt64``: truncated towards zero; ``OverflowError`` outside the range."""
    def to_uint64(self) -> int:
        """``decimal.ToUInt64``: truncated towards zero; ``OverflowError`` outside the range."""
    def to_double(self, *, dotnet: int = 9) -> float:
        """``decimal.ToDouble``, bit for bit; from ``dotnet=11`` the nearest double."""
    def to_single(self, *, dotnet: int = 9) -> float:
        """``decimal.ToSingle``: ``to_double`` narrowed to 32 bits."""
    def __int__(self) -> int: ...
    def __float__(self) -> float: ...

ZERO: Final[NetDecimal]
ONE: Final[NetDecimal]
MINUS_ONE: Final[NetDecimal]
MAX_VALUE: Final[NetDecimal]
MIN_VALUE: Final[NetDecimal]

def total(values: Iterable[Operand]) -> NetDecimal:
    """Sum a sequence left to right, fitting every partial sum as .NET does; an empty sequence gives 0."""

def mean(values: Iterable[Operand]) -> NetDecimal:
    """Average of a sequence (sum divided by the item count); ``ValueError`` when empty."""

def dot(xs: Iterable[Operand], ys: Iterable[Operand]) -> NetDecimal:
    """Dot product of two sequences of the same length; ``ValueError`` when the lengths differ."""

class Raw:
    """JSON text already formatted; ``dumps`` inserts it as is (not validated)."""

    text: str
    def __init__(self, text: str) -> None: ...

def dumps(
    tree: object,
    *,
    dates: str = "datetime",
    dotnet: int = 9,
    style: str = "newtonsoft",
    numbers_as_strings: bool = False,
) -> bytes:
    """The bytes Newtonsoft.Json writes (compact, UTF-8, insertion order); ``TypeError`` for an unknown type (counted).

    ``dotnet=3`` writes doubles as .NET Core 3.0 and 3.1 do. ``style="stj"`` writes what System.Text.Json writes with its
    default encoder (ASCII only, a double without ``.0``); ``numbers_as_strings=True`` is ``JsonNumberHandling.WriteAsString``.
    In that style a value .NET refuses (NaN, an infinity, an integer of more than 64 bits, 64 levels of nesting) raises
    ``ValueError``.
    """

def loads(data: bytes | str, *, numbers: str = "decimal", style: str = "newtonsoft") -> object:
    """Parse JSON; integers to ``int``, numbers with a fraction or exponent to ``NetDecimal`` (``numbers="float"``: ``float``).

    ``style="stj"`` reads as System.Text.Json's ``Utf8JsonReader`` does: a byte order mark, more than 64 levels of nesting and a
    lone surrogate escape are refused, and a decimal is rounded as ``GetDecimal`` rounds it.
    """

def unknown_type_count() -> int:
    """Values ``dumps`` refused because of their type."""

def reset_unknown_type_count() -> None:
    """Reset ``unknown_type_count()``."""
