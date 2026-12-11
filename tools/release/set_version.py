"""Write one version number to every file that holds it: set_version.py 1.2.3 (or `make version V=1.2.3`).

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


def main(version: str) -> None:
    """Edit the version files, the changelog and the Cargo lock files."""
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
        sys.exit("usage: set_version.py X.Y.Z")
    main(sys.argv[1])
