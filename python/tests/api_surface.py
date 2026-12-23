"""The public surface of the Python package, recorded so that a release can only add to it.

``collect()`` describes what the package exposes today; ``tests/data/api_surface.json`` is what it exposed when it was recorded.
``problems(recorded, current)`` lists what a user of the recorded surface would lose: a missing name, a missing parameter,
a renamed parameter, a new parameter without a default, a changed enum value. Additions are never a problem.

    python tests/api_surface.py            # print the current surface
    python tests/api_surface.py --update   # merge today's surface into the record (refuses if anything would be lost)
"""

from __future__ import annotations

import inspect
import json
import sys
from pathlib import Path
from typing import Any

import netdecimal
import netdecimal.wire as wire

RECORD = Path(__file__).resolve().parent / "data" / "api_surface.json"
_VARIADIC = (inspect.Parameter.VAR_POSITIONAL, inspect.Parameter.VAR_KEYWORD)


def _params(obj: Any) -> list[list[Any]] | None:
    """Parameters as ``[name, kind, has_default]`` (no annotations: their text differs between Python versions), or None."""
    try:
        sig = inspect.signature(obj)
    except (TypeError, ValueError):
        return None
    return [[p.name, p.kind.name, p.default is not inspect.Parameter.empty] for p in sig.parameters.values()]


_NOT_API = {
    "__doc__",
    "__module__",
    "__dict__",
    "__weakref__",
    "__firstlineno__",
    "__static_attributes__",
    "__annotations__",
    "__qualname__",
    "__slots__",
    "__match_args__",
    "__abstractmethods__",
    "_abc_impl",
}


def _kind(attr: Any) -> str:
    if isinstance(attr, property) or type(attr).__name__ == "getset_descriptor":
        return "property"
    if isinstance(attr, staticmethod):
        return "staticmethod"
    if isinstance(attr, classmethod):
        return "classmethod"
    return "method" if callable(attr) or type(attr).__name__ in {"method_descriptor", "wrapper_descriptor"} else "attribute"


def _members(cls: type) -> dict[str, Any]:
    """Public names of a class, plus the special methods it defines itself (those are part of how users call it)."""
    out: dict[str, Any] = {}
    for name in sorted(dir(cls)):
        own_special = name.startswith("__") and name.endswith("__") and name in cls.__dict__
        if (name.startswith("_") and not own_special) or name in _NOT_API:
            continue
        kind = _kind(inspect.getattr_static(cls, name))
        entry: dict[str, Any] = {"kind": kind}
        if kind in {"method", "staticmethod", "classmethod"}:
            entry["params"] = _params(getattr(cls, name))
        out[name] = entry
    return out


def collect() -> dict[str, Any]:
    """Describe the surface the installed package exposes."""
    rust = netdecimal.BACKEND == "rust"
    surface: dict[str, Any] = {
        "netdecimal": {
            "__all__": sorted(netdecimal.__all__),
            "constants": {"MAX_VALUE": str(netdecimal.MAX_VALUE), "MIN_VALUE": str(netdecimal.MIN_VALUE)},
            "functions": {n: _params(getattr(netdecimal, n)) for n in ("total", "mean", "dot")},
            "classes": {"NetDecimalPy": _members(netdecimal.NetDecimalPy)},
            "enums": {"MidpointRounding": {m.name: m.value for m in netdecimal.MidpointRounding}},
        },
    }
    surface["netdecimal.wire"] = {
        "__all__": sorted(wire.__all__),
        "functions": {n: _params(getattr(wire, n)) for n in ("dumps", "loads", "shadow")},
    }
    if rust:
        surface["netdecimal"]["classes"]["NetDecimal"] = _members(netdecimal.NetDecimal)
    surface["requires_rust"] = ["netdecimal.classes.NetDecimal"]
    return surface


def _param_problems(where: str, old: list[list[Any]] | None, new: list[list[Any]] | None) -> list[str]:
    if old is None or new is None:  # signature not introspectable on one side: the name check is all we can do
        return []
    out: list[str] = []
    by_name = {p[0]: p for p in new}
    for i, (name, kind, has_default) in enumerate(old):
        if name not in by_name:
            out.append(f"{where}: parameter {name!r} is gone")
            continue
        n = by_name[name]
        if n[1] != kind:
            out.append(f"{where}: parameter {name!r} changed kind {kind} -> {n[1]}")
        if has_default and not n[2]:
            out.append(f"{where}: parameter {name!r} lost its default")
        if kind in {"POSITIONAL_ONLY", "POSITIONAL_OR_KEYWORD"} and (i >= len(new) or new[i][0] != name):
            out.append(f"{where}: parameter {name!r} moved (positional calls would break)")
    old_names = {p[0] for p in old}
    for name, kind, has_default in new:
        if name not in old_names and not has_default and kind not in {p.name for p in _VARIADIC}:
            out.append(f"{where}: new parameter {name!r} has no default (existing calls would break)")
    return out


def problems(recorded: dict[str, Any], current: dict[str, Any]) -> list[str]:
    """Everything a user of ``recorded`` would lose with ``current``."""
    out: list[str] = []
    skip = set(recorded.get("requires_rust", [])) if netdecimal.BACKEND != "rust" else set()
    for mod, old in recorded.items():
        if mod == "requires_rust":
            continue
        new = current.get(mod, {})
        out += [f"{mod}: {n!r} is no longer exported" for n in sorted(set(old["__all__"]) - set(new.get("__all__", [])))]
        for name, value in old.get("constants", {}).items():
            if new.get("constants", {}).get(name) != value:
                out.append(f"{mod}.{name}: value changed {value} -> {new.get('constants', {}).get(name)}")
        for name, params in old.get("functions", {}).items():
            if name not in new.get("functions", {}):
                out.append(f"{mod}.{name}: function is gone")
            else:
                out += _param_problems(f"{mod}.{name}", params, new["functions"][name])
        for cname, members in old.get("classes", {}).items():
            if f"{mod}.classes.{cname}" in skip:
                continue
            ncls = new.get("classes", {}).get(cname)
            if ncls is None:
                out.append(f"{mod}.{cname}: class is gone")
                continue
            for mname, entry in members.items():
                nentry = ncls.get(mname)
                if nentry is None:
                    out.append(f"{mod}.{cname}.{mname}: is gone")
                    continue
                if nentry["kind"] != entry["kind"]:
                    out.append(f"{mod}.{cname}.{mname}: kind changed {entry['kind']} -> {nentry['kind']}")
                out += _param_problems(f"{mod}.{cname}.{mname}", entry.get("params"), nentry.get("params"))
        for ename, members in old.get("enums", {}).items():
            nenum = new.get("enums", {}).get(ename, {})
            for k, v in members.items():
                if nenum.get(k) != v:
                    out.append(f"{mod}.{ename}.{k}: missing or value changed (was {v!r})")
    return out


def _merge(recorded: dict[str, Any], current: dict[str, Any]) -> dict[str, Any]:
    """Today's surface, keeping what was recorded (so a bad merge cannot hide a loss: ``problems`` must be empty first)."""
    merged = json.loads(json.dumps(current))
    for mod, old in recorded.items():
        if mod == "requires_rust":
            continue
        if mod not in merged:
            merged[mod] = old
            continue
        for cname, members in old.get("classes", {}).items():
            merged[mod].setdefault("classes", {}).setdefault(cname, members)
    return merged


if __name__ == "__main__":
    now = collect()
    if "--update" not in sys.argv:
        print(json.dumps(now, indent=2, sort_keys=True))
        raise SystemExit(0)
    if netdecimal.BACKEND != "rust":
        raise SystemExit("record the surface with the compiled backend (make build)")
    old = json.loads(RECORD.read_text()) if RECORD.exists() else {}
    lost = problems(old, now) if old else []
    if lost:
        raise SystemExit("refusing to update, this would lose:\n  " + "\n  ".join(lost))
    RECORD.parent.mkdir(parents=True, exist_ok=True)
    RECORD.write_text(json.dumps(_merge(old, now), indent=2, sort_keys=True) + "\n")
    print(f"recorded {RECORD}")
