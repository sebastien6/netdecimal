"""Copies the interactive chart pages of netdecimal-bench into site/benchmarks/ and writes an index page for them.

    python tools/docs/benchmarks.py BENCH_RESULTS_DIR SITE_DIR

Only ``.html`` pages (plotly, loading plotly.js from its CDN) and the ``.png`` next to them are copied. A results folder without a page
gives no index and no ``benchmarks/`` folder, so the site links to it only when it exists (the exit code is 0 either way).
"""

import html
import shutil
import sys
from pathlib import Path


def main(results: Path, site: Path) -> int:
    pages = sorted(results.rglob("*.html")) if results.is_dir() else []
    if not pages:
        print(f"no chart pages in {results}: no benchmarks/ in the site")
        return 0
    out = site / "benchmarks"
    items = []
    for page in pages:
        rel = page.relative_to(results)
        for source in (page, page.with_suffix(".png")):
            if source.is_file():
                target = out / source.relative_to(results)
                target.parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(source, target)
        label = html.escape(rel.with_suffix("").as_posix())
        items.append(f'  <li><a href="{html.escape(rel.as_posix())}">{label}</a></li>')
    (out / "index.html").write_text(
        '<!doctype html>\n<html lang="en">\n<meta charset="utf-8">\n<meta name="viewport" content="width=device-width, initial-scale=1">\n'
        "<title>netdecimal benchmarks</title>\n"
        "<style>\n  body { font: 1rem/1.6 system-ui, sans-serif; max-width: 40rem; margin: 3rem auto; padding: 0 1rem; }\n"
        "  @media (prefers-color-scheme: dark) { body { background: #111; color: #ddd; } a { color: #7ab7ff; } }\n</style>\n"
        "<h1>netdecimal benchmarks</h1>\n"
        "<p>Interactive charts (hover shows the values; plotly.js loads from a CDN, so they need internet). Measured against real .NET runtimes "
        'with <a href="https://github.com/sebastien6/netdecimal-bench">netdecimal-bench</a>; the method is in '
        '<a href="https://github.com/sebastien6/netdecimal-bench/blob/main/bench/protocol/METHOD.md">METHOD.md</a>.</p>\n<ul>\n'
        + "\n".join(items)
        + "\n</ul>\n</html>\n",
        encoding="utf-8",
    )
    print(f"{len(pages)} chart pages copied to {out}")
    return 0


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    sys.exit(main(Path(sys.argv[1]), Path(sys.argv[2])))
