"""netdecimal: the arithmetic of .NET System.Decimal (no .NET needed).

``NetDecimal`` is the compiled (Rust) implementation when the extension is available and the pure-Python reference otherwise;
``NetDecimalPy`` is always the pure-Python one (used by the tests as the oracle of the compiled one).
``total``, ``mean`` and ``dot`` process a whole sequence in one call, which avoids the per-item cost of crossing into Rust.
"""

from ._core import MidpointRounding, NumberStyles
from ._core import NetDecimal as NetDecimalPy
from ._core import dot as _dot_py
from ._core import mean as _mean_py
from ._core import total as _total_py

try:
    from ._rs import NetDecimal, dot, mean, total

    BACKEND = "rust"
except ImportError:  # pragma: no cover - platform without a wheel
    NetDecimal = NetDecimalPy  # type: ignore[misc,assignment]
    total, mean, dot = _total_py, _mean_py, _dot_py  # type: ignore[assignment]
    BACKEND = "python"

ZERO = NetDecimal("0")
ONE = NetDecimal("1")
MINUS_ONE = NetDecimal("-1")
MAX_VALUE = NetDecimal("79228162514264337593543950335")
MIN_VALUE = NetDecimal("-79228162514264337593543950335")

__all__ = [
    "BACKEND",
    "MAX_VALUE",
    "MINUS_ONE",
    "MIN_VALUE",
    "ONE",
    "ZERO",
    "MidpointRounding",
    "NetDecimal",
    "NetDecimalPy",
    "NumberStyles",
    "dot",
    "mean",
    "total",
]
__version__ = "1.4.0rc3"
