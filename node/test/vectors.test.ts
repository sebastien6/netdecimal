// The same recorded answers of the real .NET as the Python tests (testdata/dotnet, no .NET needed).
import { describe, expect, test } from "vitest";
import { NetDecimal, OverflowError } from "../ts/index.ts";
import { Double, dumps } from "../ts/wire.ts";
import { build, doubleFromHex, evaluate, lines } from "./helpers.ts";

// Remainder of extreme operands: .NET itself is inexact there (documented, not reproduced).
const KNOWN_VALUE_DIFFS = new Set(["79228162514264337593543950335", "79228162514264337593543950334"]);

const numeric = (text: string): string => new NetDecimal(text).hashKey();

test("114,543 operations recorded from System.Decimal", () => {
  const inputs = lines("vector-inputs.txt.gz");
  const expected = lines("vector-expected-dotnet.txt.gz");
  expect(inputs).toHaveLength(114_543);
  expect(expected).toHaveLength(114_543);
  let identical = 0;
  let values = 0;
  inputs.forEach((input, i) => {
    const want = expected[i]!;
    const got = evaluate(input);
    if (got === want) identical += 1;
    else {
      expect(got.startsWith("ERR") || want.startsWith("ERR"), `error class: ${input}`).toBe(false);
      if (numeric(got) !== numeric(want)) {
        const [op, a, b] = input.split("|") as [string, string, string];
        expect(op === "rem" && b === "1.0000000000000000000000000001" && KNOWN_VALUE_DIFFS.has(a.replace(/^-/, "")), input).toBe(true);
        values += 1;
      }
    }
  });
  expect(values).toBeLessThanOrEqual(3);
  // the scale of every result is .NET's too: only the known remainders differ
  expect(identical).toBeGreaterThanOrEqual(inputs.length - 3);
});

describe.each([
  ["from_double_vectors.txt.gz", [4, 6, 9, 10]], // .NET 10 still does the 15-digit cast (measured on 10.0.16)
  ["from_double_exact_vectors.txt.gz", [11, 12]], // the exact cast starts in .NET 11
] as const)("(decimal)double: %s", (file, versions) => {
  test.each([...versions])("dotnet %i", (dotnet) => {
    const rows = lines(file);
    expect(rows).toHaveLength(200_000);
    const wrong: string[] = [];
    for (const row of rows) {
      const [hex, ...want] = row.split("|");
      let got: string;
      try {
        const v = NetDecimal.fromDouble(doubleFromHex(hex!), { dotnet });
        got = `${v}|${v.scale}`;
      } catch (error) {
        if (!(error instanceof OverflowError)) throw error;
        got = "ERR:overflow";
      }
      if (got !== want.join("|")) wrong.push(`${hex} want ${want.join("|")} got ${got}`);
    }
    expect(wrong.slice(0, 5)).toEqual([]);
  });
});

describe.each([
  ["from_single_vectors.txt.gz", [4, 6, 9, 10]], // 7 digits up to .NET 10 (measured on 3.1, 5, 6, 7, 9 and 10)
  ["from_single_exact_vectors.txt.gz", [11, 12]], // exact from .NET 11
] as const)("(decimal)float: %s", (file, versions) => {
  test.each([...versions])("dotnet %i", (dotnet) => {
    const rows = lines(file);
    expect(rows).toHaveLength(50_000);
    const view = new DataView(new ArrayBuffer(4));
    const wrong: string[] = [];
    for (const row of rows) {
      const [hex, ...want] = row.split("|");
      view.setUint32(0, Number.parseInt(hex!, 16));
      let got: string;
      try {
        const v = NetDecimal.fromSingle(view.getFloat32(0), { dotnet });
        got = `${v}|${v.scale}`;
      } catch (error) {
        if (!(error instanceof OverflowError)) throw error;
        got = "ERR:overflow";
      }
      if (got !== want.join("|")) wrong.push(`${hex} want ${want.join("|")} got ${got}`);
    }
    expect(wrong.slice(0, 5)).toEqual([]);
  });
});

test("8,300 documents recorded from Newtonsoft.Json", () => {
  const rows = lines("wire-dotnet.tsv.gz");
  expect(rows).toHaveLength(8300);
  const wrong: string[] = [];
  for (const row of rows) {
    const [tree, want] = row.split("\t") as [string, string];
    const got = dumps(build(JSON.parse(tree)));
    if (!got.equals(Buffer.from(want, "base64"))) wrong.push(`${Buffer.from(want, "base64")} got ${got}`);
  }
  expect(wrong.slice(0, 3)).toEqual([]);
});

test("doubles written by Newtonsoft.Json on .NET Core 3.1 and on .NET 5 to 11", () => {
  const rows = lines("wire_double_core3_vectors.txt.gz");
  expect(rows).toHaveLength(7560);
  const wrong: string[] = [];
  let different = 0;
  for (const row of rows) {
    const [hex, core3, later] = row.split("\t") as [string, string, string];
    const x = new Double(doubleFromHex(hex));
    if (dumps(x, { dotnet: 3 }).toString() !== core3) wrong.push(`${hex} .NET Core 3.1 wants ${core3}`);
    if (dumps(x).toString() !== later) wrong.push(`${hex} wants ${later}`);
    if (core3 !== later) different += 1;
  }
  expect(wrong.slice(0, 5)).toEqual([]);
  expect(different).toBe(3559);
});

test("dotnet is a major version number", () => {
  expect(() => dumps(1, { dotnet: 0 })).toThrow(RangeError);
  expect(dumps(new Double(1e22), { dotnet: 3 }).toString()).toBe("1E+22");
});
