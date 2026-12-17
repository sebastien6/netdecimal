"""Merge LCOV reports into SonarQube's generic coverage format.

Run from the repository root: lcov_to_sonar.py OUTPUT.xml REPORT.info...
Fails if a report covers no file of the repository, so that a broken report is not a silent 0 %.
"""

import sys
import xml.etree.ElementTree as ET
from pathlib import Path


def read(report: Path, root: Path, files: dict[str, dict[int, bool]]) -> int:
    """Add the lines of one report to files; return how many files it covered."""
    found = set()
    name = None
    for line in report.read_text(encoding="utf-8").splitlines():
        if line.startswith("SF:"):
            source = (root / line[3:]).resolve()
            inside = source.is_file() and source.is_relative_to(root)
            name = source.relative_to(root).as_posix() if inside else None
        elif line.startswith("DA:") and name:
            number, hits = line[3:].split(",")[:2]
            lines = files.setdefault(name, {})
            lines[int(number)] = lines.get(int(number), False) or int(hits) > 0
            found.add(name)
    return len(found)


def main(output: str, *reports: str) -> None:
    """Write the merged reports to output."""
    root = Path.cwd().resolve()
    files: dict[str, dict[int, bool]] = {}
    for report in reports:
        count = read(Path(report), root, files)
        if not count:
            sys.exit(f"{report}: no file of this repository")
        print(f"{report}: {count} files")

    coverage = ET.Element("coverage", version="1")
    for name, lines in sorted(files.items()):
        element = ET.SubElement(coverage, "file", path=name)
        for number, covered in sorted(lines.items()):
            ET.SubElement(element, "lineToCover", lineNumber=str(number), covered=str(covered).lower())
        print(f"  {name}: {sum(lines.values())}/{len(lines)} lines")
    ET.ElementTree(coverage).write(output, encoding="utf-8")


if __name__ == "__main__":
    main(*sys.argv[1:])
