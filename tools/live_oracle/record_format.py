"""Writes ``testdata/dotnet/format_vectors.txt.gz`` from the inputs of ``gen_format.py`` and the answers of three runtimes.

    record_format.py inputs.txt expected_net8.txt expected_net6.txt expected_net5.txt OUT.txt.gz

.NET 7 to 11 answer alike, .NET 6 differs by ``R`` (refused for a decimal), .NET Core 3.1 and 5 also by the precision (at most two digits).
"""

import gzip
import sys

HEAD = (
    "# decimal text|hex of the UTF-8 format|culture|result on .NET 7 to 11 (dotnet=9)|result on .NET 6 (dotnet=6)|result on .NET Core 3.1 and 5 "
    "(dotnet=5); each the hex of the UTF-8 text or ERR:Format; recorded from decimal.ToString(format, culture), ICU 74; see tools/live_oracle/gen_format.py\n"
)


def main(inputs: str, net8: str, net6: str, net5: str, out: str) -> None:
    lines = open(inputs).read().splitlines()
    answers = [open(p).read().split("\n")[:-1] for p in (net8, net6, net5)]
    if any(len(a) != len(lines) for a in answers):
        sys.exit("every answers file needs one line per input")
    rows = []
    for k, line in enumerate(lines):
        _, text, hexed, culture = line.split("|")
        rows.append("|".join([text, hexed, culture, answers[0][k], answers[1][k], answers[2][k]]))
    with gzip.GzipFile(out, "wb", mtime=0) as f:
        f.write((HEAD + "\n".join(rows) + "\n").encode())
    print(f"recorded {len(rows)} cases in {out}")


if __name__ == "__main__":
    main(*sys.argv[1:6])
