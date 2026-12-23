"""Write one version number to every file that holds it: set_version.py 1.2.3 (or `make version V=1.2.3`).

The argument may also be patch, minor, major or preview: the next version is worked out from crates/netdecimal-core/Cargo.toml
(the release workflow "Bump version" uses that).

A preview is `X.Y.Z-preview.N` (Cargo, npm, the git tag) and `X.Y.ZrcN` in the Python files: PEP 440 reads "preview" as "rc",
so both name the same release. A preview is only published on GitHub, never to PyPI, npm or crates.io.
From a stable 1.3.4, `preview` gives 1.4.0-preview.1; from a preview it gives the next number; `minor` ends the preview as 1.4.0.

The release workflow refuses a tag that does not agree with all of them.
"""

import datetime
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
OWN = r'^(version = ")[^"]+(")'
CORE = r'^(netdecimal-core = \{ path = "[^"]+", version = ")[^"]+(")'
# Each file with the patterns to rewrite and the spelling it takes: "semver" (1.4.0-preview.1) or "pep440" (1.4.0rc1).
FILES = {
    "crates/netdecimal-core/Cargo.toml": ([OWN], "semver"),
    "crates/netdecimal-py/Cargo.toml": ([OWN, CORE], "semver"),
    "python/pyproject.toml": ([OWN], "pep440"),
    "python/src/netdecimal/__init__.py": ([r'^(__version__ = ")[^"]+(")'], "pep440"),
    "node/package.json": ([r'^(  "version": ")[^"]+(")'], "semver"),
    "crates/netdecimal-node/Cargo.toml": ([OWN, CORE], "semver"),
    "python/uv.lock": ([r'^(name = "netdecimal"\nversion = ")[^"]+(")'], "pep440"),
}
VERSION = re.compile(r"(\d+)\.(\d+)\.(\d+)(?:-preview\.([1-9]\d*))?")
LOCKED = ["Cargo.toml", "crates/netdecimal-core/fuzz/Cargo.toml"]  # the workspace and the fuzz crate


def parse(version: str) -> tuple[int, int, int, int | None]:
    """(major, minor, patch, preview number or None) of 1.2.3 or 1.2.3-preview.4."""
    match = VERSION.fullmatch(version)
    if match is None:
        sys.exit(f"not a version such as 1.2.3 or 1.2.3-preview.1: {version!r}")
    major, minor, patch, preview = match.groups()
    return int(major), int(minor), int(patch), None if preview is None else int(preview)


def pep440(version: str) -> str:
    """The Python spelling: 1.4.0-preview.2 is 1.4.0rc2 (PEP 440 normalises "preview" to "rc")."""
    major, minor, patch, preview = parse(version)
    return f"{major}.{minor}.{patch}" + ("" if preview is None else f"rc{preview}")


def bump(current: str, kind: str) -> str:
    """The version after `current` for patch, minor, major or preview."""
    major, minor, patch, preview = parse(current)
    if preview is None:
        return {
            "major": f"{major + 1}.0.0",
            "minor": f"{major}.{minor + 1}.0",
            "patch": f"{major}.{minor}.{patch + 1}",
            "preview": f"{major}.{minor + 1}.0-preview.1",
        }[kind]
    # Inside a preview of X.Y.0: another preview, or the final X.Y.0. A patch or a major bump of a preview makes no sense.
    if kind == "preview":
        return f"{major}.{minor}.{patch}-preview.{preview + 1}"
    if kind == "minor":
        return f"{major}.{minor}.{patch}"
    sys.exit(f"{current} is a preview: use preview for the next one or minor to release {major}.{minor}.{patch}")


def next_version(kind: str) -> str:
    """The version after the current one (crates/netdecimal-core/Cargo.toml)."""
    match = re.search(OWN, (ROOT / "crates/netdecimal-core/Cargo.toml").read_text(encoding="utf-8"), flags=re.MULTILINE)
    current = re.search(r'version = "([^"]+)"', match.group(0)) if match else None
    if current is None:
        sys.exit("cannot read the current version from crates/netdecimal-core/Cargo.toml")
    return bump(current.group(1), kind)


def main(version: str) -> None:
    """Edit the version files, the changelog and the Cargo lock files."""
    if version in ("patch", "minor", "major", "preview"):
        version = next_version(version)
    is_preview = parse(version)[3] is not None
    texts = {}
    for name, (patterns, spelling) in FILES.items():
        text = (ROOT / name).read_text(encoding="utf-8")
        written = pep440(version) if spelling == "pep440" else version
        for pattern in patterns:
            text, count = re.subn(pattern, rf"\g<1>{written}\g<2>", text, flags=re.MULTILINE)
            if count != 1:
                sys.exit(f"{name}: {count} matches for {pattern}, expected 1")
        texts[name] = text

    changelog = (ROOT / "CHANGELOG.md").read_text(encoding="utf-8")
    if not is_preview and f"## [{version}]" not in changelog:  # a preview keeps its notes under Unreleased
        heading = f"## [Unreleased]\n\n## [{version}] - {datetime.date.today().isoformat()}\n"
        texts["CHANGELOG.md"] = changelog.replace("## [Unreleased]\n", heading, 1)

    for name, text in texts.items():
        (ROOT / name).write_text(text, encoding="utf-8")
    for manifest in LOCKED:
        subprocess.run(["cargo", "update", "--quiet", "-w", "--manifest-path", str(ROOT / manifest)], check=True)
    print(f"version {version} written; check `git diff`, commit, merge, then tag v{version}")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: set_version.py X.Y.Z | X.Y.Z-preview.N | patch | minor | major | preview")
    main(sys.argv[1])
