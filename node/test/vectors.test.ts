// The same recorded answers of the real .NET as the Python tests (testdata/dotnet, no .NET needed).
import { describe, expect, test } from "vitest";
import { NetDecimal, OverflowError } from "../ts/index.ts";
import { Double, dumps, loads } from "../ts/wire.ts";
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

/** True when a tagged tree has a node for which `pick` is true. */
function has(tree: any[], pick: (node: any[]) => boolean): boolean {
  const stack = [tree];
  while (stack.length > 0) {
    const t = stack.pop()!;
    if (pick(t)) return true;
    if (t[0] === "a") stack.push(...t[1]);
    else if (t[0] === "o") stack.push(...t[1].map(([, v]: [unknown, any[]]) => v));
  }
  return false;
}

test("documents recorded from System.Text.Json on .NET 8", () => {
  const rows = lines("wire-stj-dotnet.tsv.gz");
  expect(rows.length).toBeGreaterThan(150_000);
  const wrong: string[] = [];
  let replayed = 0;
  for (const row of rows) {
    const [set, text, want] = row.split("\t") as [string, string, string];
    const tree = JSON.parse(text);
    // JavaScript has no 32-bit float; an offset of 0 is written Z by a NetDateTime, +00:00 only by a DateTimeOffset.
    if (has(tree, (n) => n[0] === "g" || (n[0] === "to" && n[8] === 0))) continue;
    const dates = has(tree, (n) => n[0] === "do") ? "date" : "datetime";
    let got: Buffer | "ERR";
    try {
      got = dumps(build(tree), { style: "stj", dates, numbersAsStrings: set === "string" });
    } catch (error) {
      if (!(error instanceof RangeError)) throw error;
      got = "ERR";
    }
    replayed += 1;
    const ok = want.startsWith("OK:") ? got !== "ERR" && got.equals(Buffer.from(want.slice(3), "base64")) : got === "ERR";
    if (!ok && wrong.length < 3) wrong.push(`${set} ${text.slice(0, 80)} want ${want.slice(0, 80)} got ${got.toString().slice(0, 80)}`);
    else if (!ok) wrong.push("");
  }
  expect(replayed).toBeGreaterThan(150_000);
  expect(wrong.slice(0, 3)).toEqual([]);
});

test("documents read by Utf8JsonReader on .NET 8", () => {
  const rows = lines("read-stj-dotnet.tsv.gz");
  expect(rows.length).toBeGreaterThan(57_000);
  const wrong: string[] = [];
  for (const row of rows) {
    const [, input, want] = row.split("\t") as [string, string, string];
    const data = Buffer.from(input, "base64");
    let tree: unknown;
    let got: "OK" | "ERR" = "OK";
    try {
      tree = loads(data, { style: "stj" });
    } catch (error) {
      if (!(error instanceof SyntaxError || error instanceof OverflowError)) throw error;
      got = "ERR";
    }
    const events = want.startsWith("OK:") ? Buffer.from(want.slice(3), "base64").toString().split(";") : [];
    if (got === "ERR" && want.startsWith("OK:")) {
      // .NET read it but could not convert a string, a name or a number (lone surrogate, not UTF-8, beyond a decimal)
      if (!events.some((e) => e === "Sx" || e === "Px" || (e.startsWith("N") && e.includes("|d=x")))) wrong.push(`refused ${data.subarray(0, 60)}`);
    } else if (got === "OK" && !want.startsWith("OK:")) wrong.push(`accepted ${data.subarray(0, 60)}`);
    else if (got === "OK") {
      const theirs = events.filter((e) => e.startsWith("N")).map((e) => e.split("|d=")[1]!.split("|")[0]!);
      const ours: string[] = [];
      const walk = (v: unknown): void => {
        if (Array.isArray(v)) v.forEach(walk);
        else if (v instanceof NetDecimal) ours.push(v.toString());
        else if (typeof v === "number" || typeof v === "bigint") ours.push(String(v));
        else if (v !== null && typeof v === "object") Object.values(v).forEach(walk);
      };
      walk(tree);
      if (theirs.length === ours.length && theirs.some((t, i) => t !== "x" && t !== ours[i]))
        wrong.push(`number ${data.subarray(0, 60)} ${theirs.slice(0, 3)} ${ours.slice(0, 3)}`);
    }
  }
  expect(wrong.slice(0, 3)).toEqual([]);
});

test("System.Text.Json style of dumps", () => {
  expect(dumps({ a: 1.5, b: new Double(100), c: new NetDecimal("1.50"), "é<": "é" }, { style: "stj" }).toString()).toBe(
    '{"a":1.5,"b":100,"c":1.50,"\\u00E9\\u003C":"\\u00E9"}',
  );
  expect(dumps([1, 1.5, new NetDecimal("2.0")], { style: "stj", numbersAsStrings: true }).toString()).toBe('["1","1.5","2.0"]');
  expect(() => dumps(Number.NaN, { style: "stj" })).toThrow(RangeError);
  expect(() => dumps(2n ** 64n, { style: "stj" })).toThrow(RangeError);
  expect(() => dumps(1, { numbersAsStrings: true })).toThrow(RangeError);
  expect(() => dumps(1, { style: "xml" as never })).toThrow(RangeError);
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
