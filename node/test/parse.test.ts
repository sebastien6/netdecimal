// decimal.TryParse in the invariant culture (NumberStyles.Number), against the answers recorded from System.Decimal (.NET 8, checked on
// 3.1 and 5 to 11): the same file as the Python tests.
import { describe, expect, test } from "vitest";
import { NetDecimal } from "../ts/index.ts";
import { lines } from "./helpers.ts";

function answer(text: string): string {
  const d = NetDecimal.tryParse(text);
  return d === null ? "false" : d.getBits().join("|");
}

/** Equal, or the one known difference: .NET keeps the sign of a zero ("-0"), this type has none. */
function same(want: string, got: string): boolean {
  if (want === got) return true;
  const w = want.split("|");
  return w.length === 4 && w[0] === "0" && w[1] === "0" && w[2] === "0" && Number(w[3]) < 0 && got === `0|0|0|${Number(w[3]) & 0x7fffffff}`;
}

test("try_parse recorded from System.Decimal", () => {
  const rows = lines("parse_vectors.txt.gz");
  expect(rows.length).toBeGreaterThanOrEqual(10_000);
  const wrong: string[] = [];
  for (const row of rows) {
    const [hex, ...rest] = row.split("|") as [string, ...string[]];
    const text = Buffer.from(hex, "hex").toString("utf8");
    const want = rest.join("|");
    const got = answer(text);
    if (!same(want, got)) wrong.push(`${JSON.stringify(text)} want ${want} got ${got}`);
  }
  expect(wrong.slice(0, 5)).toEqual([]);
});

describe("tryParse", () => {
  test.each([
    ["1.5", "1.5"],
    [" 1.5 ", "1.5"],
    ["+1.5", "1.5"],
    ["1.5-", "-1.5"],
    ["1 -", "-1"],
    ["1,000.5", "1000.5"],
    ["1,,0", "10"],
    [".5", "0.5"],
    ["5.", "5"],
    ["1.50", "1.50"],
    ["1\0\0", "1"],
    ["0.00000000000000000000000000015", "0.0000000000000000000000000002"],
  ])("accepts %j", (text, want) => {
    expect(NetDecimal.tryParse(text)?.toString()).toBe(want);
  });

  test.each(["", " ", ".", ",1", "-", "1e3", "$1", "(1.5)", "1 5", "- 1", "-1-", "1.2.3", "NaN", "٣", "\u00a01", "79228162514264337593543950336"])(
    "refuses %j",
    (text) => {
      expect(NetDecimal.tryParse(text)).toBeNull();
    },
  );

  test("is stricter than the constructor, which reads an exponent", () => {
    expect(new NetDecimal("1.5e3").toString()).toBe("1500");
    expect(NetDecimal.tryParse("1.5e3")).toBeNull();
  });

  test("a lone surrogate is not a number", () => {
    expect(NetDecimal.tryParse("1\ud800")).toBeNull();
  });

  test("TypeError for anything but a string", () => {
    for (const bad of [null, undefined, 1, 1n, ["1"]]) expect(() => NetDecimal.tryParse(bad as never)).toThrow(TypeError);
  });
});
