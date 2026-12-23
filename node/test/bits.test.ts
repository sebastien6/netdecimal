// GetBits, new decimal(int[]) and new decimal(lo, mid, hi, isNegative, scale), against the answers recorded from System.Decimal
// (.NET 8, checked on 3.1 and 5 to 11): the same file as the Python tests.
import { describe, expect, test } from "vitest";
import { MAX_VALUE, MIN_VALUE, NetDecimal, OverflowError } from "../ts/index.ts";
import { lines } from "./helpers.ts";

const ARGS: Record<string, number> = { bits: 1, frombits: 4, fromparts: 5 };

function answer(op: string, args: string[]): string {
  try {
    if (op === "bits") return new NetDecimal(args[0] ?? "").getBits().join("|");
    if (op === "frombits") return NetDecimal.fromInts(args.map(Number)).getBits().join("|");
    const [lo, mid, hi, neg, scale] = args as [string, string, string, string, string];
    return NetDecimal.fromParts(Number(lo), Number(mid), Number(hi), neg === "1", Number(scale))
      .getBits()
      .join("|");
  } catch (error) {
    if (error instanceof RangeError && !(error instanceof OverflowError)) return op === "frombits" ? "ERR:arg" : "ERR:range";
    throw error;
  }
}

test("bits recorded from System.Decimal", () => {
  const rows = lines("bits_vectors.txt.gz");
  expect(rows.length).toBeGreaterThan(20_000);
  const wrong: string[] = [];
  for (const row of rows) {
    const [op, ...rest] = row.split("|") as [string, ...string[]];
    const n = ARGS[op] as number;
    const args = rest.slice(0, n);
    const want = rest.slice(n).join("|");
    const got = answer(op, args);
    if (got !== want) wrong.push(`${op} ${args.join(" ")} want ${want} got ${got}`);
  }
  expect(wrong.slice(0, 5)).toEqual([]);
});

describe("getBits", () => {
  test("known values", () => {
    expect(new NetDecimal("1.50").getBits()).toEqual([150, 0, 0, 2 << 16]);
    expect(new NetDecimal("-1.50").getBits()).toEqual([150, 0, 0, -2147352576]);
    expect(MAX_VALUE.getBits()).toEqual([-1, -1, -1, 0]);
    expect(MIN_VALUE.getBits()).toEqual([-1, -1, -1, -(2 ** 31)]);
    expect(new NetDecimal("0.0000000000000000000000000001").getBits()).toEqual([1, 0, 0, 28 << 16]);
    expect(new NetDecimal(2n ** 64n).getBits()).toEqual([0, 0, 1, 0]);
  });

  test("round trip through fromInts", () => {
    for (const text of ["0", "1.0", "-3.140", "79228162514264337593543950335", "-0.5000000000000000000000000000"]) {
      const d = new NetDecimal(text);
      expect(NetDecimal.fromInts(d.getBits()).toString()).toBe(d.toString());
    }
  });
});

describe("fromInts", () => {
  test("keeps the scale", () => {
    expect(NetDecimal.fromInts([150, 0, 0, 2 << 16]).toString()).toBe("1.50");
    expect(NetDecimal.fromInts([150, 0, 0, -2147352576]).toString()).toBe("-1.50");
  });

  test.each([1, 0xffff, 1 << 24, 1 << 30, 29 << 16, 255 << 16, 0x7fffffff])("rejects the flags %i", (flags) => {
    expect(() => NetDecimal.fromInts([5, 0, 0, flags])).toThrow("Value was invalid.");
  });

  test("argument errors", () => {
    expect(() => NetDecimal.fromInts([1, 2, 3])).toThrow(RangeError);
    expect(() => NetDecimal.fromInts("1234" as unknown as number[])).toThrow(TypeError);
    expect(() => NetDecimal.fromInts([1.5, 0, 0, 0])).toThrow(TypeError);
    expect(() => NetDecimal.fromInts([2 ** 31, 0, 0, 0])).toThrow(OverflowError);
  });
});

describe("fromParts", () => {
  test("values", () => {
    expect(NetDecimal.fromParts(150, 0, 0, false, 2).toString()).toBe("1.50");
    expect(NetDecimal.fromParts(150, 0, 0, true, 2).toString()).toBe("-1.50");
    expect(NetDecimal.fromParts(-1, -1, -1, false, 0).equals(MAX_VALUE)).toBe(true);
    expect(NetDecimal.fromParts(-1, -1, -1, true, 0).equals(MIN_VALUE)).toBe(true);
    expect(NetDecimal.fromParts(0, 0, 0, true, 2).toString()).toBe("0.00"); // a zero has no sign here (known difference)
  });

  test("errors", () => {
    for (const scale of [29, 30, 255, -1]) expect(() => NetDecimal.fromParts(1, 0, 0, false, scale)).toThrow("Scale must be between 0 and 28.");
    expect(() => NetDecimal.fromParts(1, 0, 0, 1 as unknown as boolean, 0)).toThrow(TypeError);
    expect(() => NetDecimal.fromParts(1.5, 0, 0, false, 0)).toThrow(TypeError);
    expect(() => NetDecimal.fromParts(2 ** 31, 0, 0, false, 0)).toThrow(OverflowError);
  });
});
