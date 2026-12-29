"""JSON as .NET writes it: ``dumps`` is byte-identical to Newtonsoft.Json (default settings), ``loads`` keeps decimals exact.

``dumps(tree) -> bytes`` writes ``NetDecimal`` with its exact scale (``1.50`` stays ``1.50``), doubles the .NET way (``1E-05``),
dates as ISO 8601 and strings with the Newtonsoft escaping. An unknown type raises ``TypeError`` and is counted
(``unknown_type_count()``); there is no silent fallback. ``loads(data)`` reads integers as ``int`` and every number with a
fraction or an exponent as a ``NetDecimal`` from the exact text (``numbers="float"`` for ``float``).

``dumps(tree, style="stj")`` writes what System.Text.Json writes (default encoder; ``numbers_as_strings=True`` is
``JsonNumberHandling.WriteAsString``) and raises ``ValueError`` for what .NET refuses (NaN, infinities, integers beyond 64 bits).

``loads(data, style="stj")`` reads as ``Utf8JsonReader`` does: no byte order mark, at most 64 levels of nesting, a lone surrogate
refused, decimals rounded as ``GetDecimal`` rounds them (half up when 29 digits fit, half to even beyond scale 28).

``shadow(old_bytes, tree)`` compares ``dumps`` with the bytes another encoder produced, to check a migration on live traffic.
"""

from __future__ import annotations

import logging
from typing import Any

from ._rs import Raw, dumps, loads, reset_unknown_type_count, unknown_type_count

_log = logging.getLogger("netdecimal.wire")
_mismatches = 0


def shadow_mismatch_count() -> int:
    """Number of differences ``shadow`` has seen since the start (or the last reset)."""
    return _mismatches


def reset_shadow_mismatch_count() -> None:
    """Set ``shadow_mismatch_count()`` back to zero."""
    global _mismatches
    _mismatches = 0


def shadow(
    old_bytes: bytes,
    tree: Any,
    *,
    dates: str = "datetime",
    dotnet: int = 9,
    style: str = "newtonsoft",
    numbers_as_strings: bool = False,
) -> bool:
    """Encode ``tree`` with ``dumps`` and compare with ``old_bytes``; log and count a difference. True when identical.

    An exception of ``dumps`` counts as a difference too (and is logged), so a shadow call never breaks the request.
    """
    global _mismatches
    try:
        new = dumps(tree, dates=dates, dotnet=dotnet, style=style, numbers_as_strings=numbers_as_strings)
    except Exception:
        _mismatches += 1
        _log.exception("wire shadow: dumps failed")
        return False
    if new == old_bytes:
        return True
    _mismatches += 1
    n = next((i for i, (a, b) in enumerate(zip(old_bytes, new, strict=False)) if a != b), min(len(old_bytes), len(new)))
    _log.warning(
        "wire shadow: difference at byte %d (old %d bytes, new %d bytes): old=%r new=%r",
        n,
        len(old_bytes),
        len(new),
        old_bytes[max(0, n - 40) : n + 40],
        new[max(0, n - 40) : n + 40],
    )
    return False


__all__ = [
    "Raw",
    "dumps",
    "loads",
    "reset_shadow_mismatch_count",
    "reset_unknown_type_count",
    "shadow",
    "shadow_mismatch_count",
    "unknown_type_count",
]
