// Conversions out of a decimal, against the answers recorded from System.Decimal (.NET 9 and 11): the same file as the Python tests.
import { describe, expect, test } from "vitest";
import { MAX_VALUE, MIN_VALUE, NetDecimal, OverflowError } from "../ts/index.ts";
import { lines } from "./helpers.ts";

const hex = (bits: bigint, width: number): string => bits.toString(16).padStart(width, "0");

function answer(rawKind: string, text: string): string {
  const dotnet = rawKind.endsWith("_11") ? 11 : 9;
  const kind = rawKind.replace(/_11$/, "");
  const d = new NetDecimal(text);
  try {
    switch (kind) {
      case "byte":
        return String(d.toByte());
      case "sbyte":
        return String(d.toSByte());
      case "i16":
        return String(d.toInt16());
      case "u16":
        return String(d.toUInt16());
      case "i32":
        return String(d.toInt32());
      case "u32":
        return String(d.toUInt32());
      case "i64":
        return String(d.toInt64());
      case "u64":
        return String(d.toUInt64());
      case "cvt32":
        return String(d.round(0).toInt32()); // Convert.ToInt32 rounds to even, then converts
      case "f64": {
        const view = new DataView(new ArrayBuffer(8));
        view.setFloat64(0, d.toDouble({ dotnet }));
        return hex(view.getBigUint64(0), 16);
      }
      case "f32": {
        const view = new DataView(new ArrayBuffer(4));
        view.setFloat32(0, d.toSingle({ dotnet })); // already a float32 value: nothing is rounded again
        return hex(BigInt(view.getUint32(0)), 8);
      }
    }
  } catch (error) {
    if (error instanceof OverflowError) return "ERR:overflow";
    throw error;
  }
  throw new Error(kind);
}

test("conversions recorded from System.Decimal", () => {
  const rows = lines("convert_vectors.txt.gz");
  expect(rows.length).toBeGreaterThan(100_000);
  const wrong: string[] = [];
  for (const row of rows) {
    const [kind, text, want] = row.split("|") as [string, string, string];
    const got = answer(kind, text);
    if (got !== want) wrong.push(`${kind} ${text} want ${want} got ${got}`);
  }
  expect(wrong.slice(0, 5)).toEqual([]);
});

describe("limits", () => {
  const types = [
    ["toByte", 8, false],
    ["toSByte", 8, true],
    ["toInt16", 16, true],
    ["toUInt16", 16, false],
    ["toInt32", 32, true],
    ["toUInt32", 32, false],
    ["toInt64", 64, true],
    ["toUInt64", 64, false],
  ] as const;
  test.each(types)("%s truncates towards zero and throws OverflowError beyond the range", (method, bits, signed) => {
    const low = signed ? -(1n << BigInt(bits - 1)) : 0n;
    const high = signed ? (1n << BigInt(bits - 1)) - 1n : (1n << BigInt(bits)) - 1n;
    const call = (text: string | bigint): bigint => BigInt(new NetDecimal(text)[method]());
    expect(call(low)).toBe(low);
    expect(call(high)).toBe(high);
    expect(call(`${high}.9`)).toBe(high);
    expect(call(`${low}.9`)).toBe(low);
    expect(() => call(high + 1n)).toThrow(OverflowError);
    if (signed) expect(() => call(low - 1n)).toThrow(OverflowError);
    expect(() => new NetDecimal(MAX_VALUE)[method]()).toThrow(OverflowError);
    expect(() => new NetDecimal(MIN_VALUE)[method]()).toThrow(OverflowError);
    expect(call("-0.9")).toBe(0n);
  });

  test("64-bit results are bigint, the others numbers", () => {
    expect(typeof new NetDecimal("5").toInt32()).toBe("number");
    expect(typeof new NetDecimal("5").toInt64()).toBe("bigint");
    expect(new NetDecimal("9223372036854775807").toInt64()).toBe(9223372036854775807n);
  });

  test("the message is .NET's", () => {
    expect(() => new NetDecimal("300").toByte()).toThrow("Value was either too large or too small for an unsigned byte.");
  });
});

test("toDouble and toSingle", () => {
  expect(new NetDecimal("1.5").toDouble()).toBe(1.5);
  expect(new NetDecimal("0.1").toDouble()).toBe(0.1);
  expect(MAX_VALUE.toDouble()).toBe(7.922816251426434e28);
  expect(new NetDecimal("0.1").toSingle()).toBe(Math.fround(0.1));
  expect(new NetDecimal("0.1").toSingle()).not.toBe(new NetDecimal("0.1").toDouble());
});

test("dotnet 11 gives the nearest double, dotnet 9 the .NET formula", () => {
  const text = "499633326.13769528398641369181";
  expect(new NetDecimal(text).toDouble({ dotnet: 11 })).toBe(Number(text));
  expect(new NetDecimal(text).toDouble()).not.toBe(Number(text)); // the formula rounds twice: one unit in the last place away
  expect(new NetDecimal("0.1").toDouble({ dotnet: 11 })).toBe(0.1);
  expect(() => new NetDecimal("1").toDouble({ dotnet: 0 })).toThrow(RangeError);
  expect(() => new NetDecimal("1").toDouble({ dotnet: 1.5 })).toThrow(TypeError);
});
