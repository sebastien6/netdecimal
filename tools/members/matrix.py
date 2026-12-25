"""Which public members of System.Decimal, and which Math and Convert overloads that take or return a decimal, each .NET version has.

``python matrix.py DIR VERSION...`` reads ``DIR/m<VERSION>.txt`` (what ``Members.dll`` printed on that runtime, see ``run.sh``) and writes
``testdata/dotnet/decimal_members_by_version.tsv``: member, first version that has it, last version that has it.
"""

from __future__ import annotations

import sys
from pathlib import Path

OUT = Path(__file__).resolve().parents[2] / "testdata" / "dotnet" / "decimal_members_by_version.tsv"


def main(folder: Path, versions: list[str]) -> None:
    sets = {v: set((folder / f"m{v}.txt").read_text().splitlines()) for v in versions}
    rows = []
    for member in sorted(set().union(*sets.values())):
        has = [member in sets[v] for v in versions]
        first = versions[has.index(True)]
        last = versions[len(has) - 1 - has[::-1].index(True)]
        rows.append(f"{member}\t{first}\t{last}")
    header = "# member (class, signature), first version, last version. Runtimes: " + ", ".join(versions)
    OUT.write_text(header + "\n" + "\n".join(rows) + "\n")
    print(f"{len(rows)} members written to {OUT}")


if __name__ == "__main__":
    main(Path(sys.argv[1]), sys.argv[2:])
