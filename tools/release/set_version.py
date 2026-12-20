"""Write one version number to every file that holds it: set_version.py 1.2.3 (or `make version V=1.2.3`).

The argument may also be patch, minor or major: the next version is worked out from core/Cargo.toml
(the release workflow "Bump version" uses that).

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
FILES = {
    "core/Cargo.toml": [OWN],
    "Cargo.toml": [OWN, CORE],
    "pyproject.toml": [OWN],
    "src/netdecimal/__init__.py": [r'^(__version__ = ")[^"]+(")'],
    "node/package.json": [r'^(  "version": ")[^"]+(")'],
    "node/Cargo.toml": [OWN, CORE],
    "uv.lock": [r'^(name = "netdecimal"\nversion = ")[^"]+(")'],
}
LOCKED = ["Cargo.toml", "node/Cargo.toml", "core/fuzz/Cargo.toml"]


def next_version(kind: str) -> str:
    """The version after the current one (core/Cargo.toml) for patch, minor or major."""
    match = re.search(OWN, (ROOT / "core/Cargo.toml").read_text(encoding="utf-8"), flags=re.MULTILINE)
    current = re.search(r'version = "(\d+)\.(\d+)\.(\d+)"', match.group(0)) if match else None
    if current is None:
        sys.exit("cannot read the current version from core/Cargo.toml")
    major, minor, patch = (int(n) for n in current.groups())
    return {"major": f"{major + 1}.0.0", "minor": f"{major}.{minor + 1}.0", "patch": f"{major}.{minor}.{patch + 1}"}[kind]


def main(version: str) -> None:
    """Edit the version files, the changelog and the Cargo lock files."""
    if version in ("patch", "minor", "major"):
        version = next_version(version)
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        sys.exit(f"not a version such as 1.2.3: {version!r}")
    texts = {}
    for name, patterns in FILES.items():
        text = (ROOT / name).read_text(encoding="utf-8")
        for pattern in patterns:
            text, count = re.subn(pattern, rf"\g<1>{version}\g<2>", text, flags=re.MULTILINE)
            if count != 1:
                sys.exit(f"{name}: {count} matches for {pattern}, expected 1")
        texts[name] = text

    changelog = (ROOT / "CHANGELOG.md").read_text(encoding="utf-8")
    if f"## [{version}]" not in changelog:
        heading = f"## [Unreleased]\n\n## [{version}] - {datetime.date.today().isoformat()}\n"
        texts["CHANGELOG.md"] = changelog.replace("## [Unreleased]\n", heading, 1)

    for name, text in texts.items():
        (ROOT / name).write_text(text, encoding="utf-8")
    for manifest in LOCKED:
        subprocess.run(["cargo", "update", "--quiet", "-w", "--manifest-path", str(ROOT / manifest)], check=True)
    print(f"version {version} written; check `git diff`, commit, merge, then tag v{version}")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: set_version.py X.Y.Z | patch | minor | major")
    main(sys.argv[1])
