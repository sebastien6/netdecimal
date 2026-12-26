// Math.Round with the five modes of .NET Core 3.0 and later, against answers recorded from the real runtime (same file as the Python tests).
import { expect, test } from "vitest";
import { MidpointRounding, NetDecimal } from "../ts/index.ts";
import { lines } from "./helpers.ts";

test("40,000 roundings recorded from System.Decimal", () => {
  const rows = lines("round_vectors.txt.gz");
  expect(rows).toHaveLength(40_000);
  const wrong: string[] = [];
  for (const row of rows) {
    const bar = row.lastIndexOf("|");
    const [, a, , dp, mode] = row.slice(0, bar).split("|") as [string, string, string, string, string];
    const got = new NetDecimal(a).round(Number(dp), mode as MidpointRounding).toString();
    if (got !== row.slice(bar + 1)) wrong.push(`${row} got ${got}`);
  }
  expect(wrong.slice(0, 5)).toEqual([]);
});

test.each([
  ["2.5", MidpointRounding.ToZero, "2"],
  ["-2.5", MidpointRounding.ToZero, "-2"],
  ["-2.5", MidpointRounding.ToNegativeInfinity, "-3"],
  ["-2.5", MidpointRounding.ToPositiveInfinity, "-2"],
  ["2.1", MidpointRounding.ToPositiveInfinity, "3"],
  ["-0.4", MidpointRounding.ToPositiveInfinity, "0"],
  ["2.5", MidpointRounding.AwayFromZero, "3"],
  ["2.5", MidpointRounding.ToEven, "2"],
] as const)("round %s by %s", (value, mode, want) => {
  expect(new NetDecimal(value).round(0, mode).toString()).toBe(want);
});
