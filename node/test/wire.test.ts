import * as fc from "fast-check";
import { describe, expect, test } from "vitest";
import { NetDecimal, OverflowError } from "../ts/index.ts";
import {
  Double,
  dumps,
  loads,
  NetDate,
  NetDateTime,
  Raw,
  resetShadowMismatchCount,
  resetUnknownTypeCount,
  setShadowLogger,
  shadow,
  shadowMismatchCount,
  unknownTypeCount,
} from "../ts/wire.ts";

const text = (v: unknown, options = {}) => dumps(v, options).toString();
const d = (s: string) => new NetDecimal(s);

describe("dumps", () => {
  test("decimals keep their scale, whole ones get .0", () => {
    for (const [value, want] of [
      ["1.50", "1.50"],
      ["100", "100.0"],
      ["0", "0.0"],
      ["-7", "-7.0"],
      ["0.0", "0.0"],
      ["79228162514264337593543950335", "79228162514264337593543950335.0"],
    ] as const)
      expect(text(d(value))).toBe(want);
  });

  test.each([
    [1.5, "1.5"],
    [-0, "-0.0"],
    [1e-5, "1E-05"],
    [1e22, "1E+22"],
    [1e17, "1E+17"],
    [1e16, "10000000000000000.0"],
    [1216769381337202.25, "1216769381337202.2"],
    [0.0001, "0.0001"],
    [5e-324, "5E-324"],
    [-2.5e-7, "-2.5E-07"],
    [Number.NaN, '"NaN"'],
    [Infinity, '"Infinity"'],
    [-Infinity, '"-Infinity"'],
  ])("double %s", (x, want) => expect(text(x)).toBe(want));

  test("numbers: safe integers are integers, Double is a double", () => {
    expect(text([1, -0, 100, new Double(100), new Double(1), 2n ** 200n, -(2n ** 70n)])).toBe(`[1,-0.0,100,100.0,1.0,${2n ** 200n},${-(2n ** 70n)}]`);
  });

  test("strings", () => {
    expect(text('a"b\\c\b\t\n\f\r\x1f\x7f')).toBe('"a\\"b\\\\c\\b\\t\\n\\f\\r\\u001f\x7f"');
    expect(text("<>&'")).toBe(`"<>&'"`);
    expect(text("\u0085  ")).toBe('"\\u0085\\u2028\\u2029"');
    expect(text("é€😀")).toBe('"é€😀"');
    expect(text("\ud800")).toBe('"�"');
  });

  test("dates", () => {
    const at = { year: 2026, month: 12, day: 1, hour: 10 };
    expect(text(new NetDateTime(at))).toBe('"2026-12-01T10:00:00"');
    expect(text(new NetDateTime({ ...at, ticks: 1 }))).toBe('"2026-12-01T10:00:00.0000001"');
    expect(text(new NetDateTime({ ...at, offset: "Z" }))).toBe('"2026-12-01T10:00:00Z"');
    expect(text(new NetDateTime({ ...at, offset: 0 }))).toBe('"2026-12-01T10:00:00+00:00"');
    expect(text(new NetDateTime({ ...at, offset: -330 }))).toBe('"2026-12-01T10:00:00-05:30"');
    expect(text(new Date(Date.UTC(2026, 11, 1, 10, 0, 0, 120)))).toBe('"2026-12-01T10:00:00.12Z"');
    expect(text(new NetDate(2026, 12, 1))).toBe('"2026-12-01T00:00:00"');
    expect(text(new NetDate(2024, 2, 29), { dates: "date" })).toBe('"2024-02-29"');
    expect(() => new NetDate(2025, 2, 29)).toThrow(RangeError);
    expect(() => new NetDate(1900, 2, 29)).toThrow(RangeError);
    expect(() => new NetDateTime({ ...at, hour: 24 })).toThrow(RangeError);
    expect(() => dumps(new Date(Number.NaN))).toThrow(RangeError);
    expect(() => dumps(1, { dates: "x" as never })).toThrow(RangeError);
  });

  test("containers, Raw and key order", () => {
    expect(text({ b: 1, a: new Raw("[1, 2]") })).toBe('{"b":1,"a":[1, 2]}');
    expect(
      text(
        new Map([
          ["10", 1],
          ["2", 2],
        ]),
      ),
    ).toBe('{"10":1,"2":2}');
    expect(text(Object.assign(Object.create(null), { a: [true, false, null] }))).toBe('{"a":[true,false,null]}');
    expect(text({})).toBe("{}");
    expect(text([])).toBe("[]");
    expect(() => new Raw(1 as never)).toThrow(TypeError);
    expect(() => new Double("1" as never)).toThrow(TypeError);
  });

  test("unknown types fail closed and are counted", () => {
    resetUnknownTypeCount();
    class Dto {
      a = 1;
    }
    const bad = [undefined, () => 1, Symbol("s"), new Set([1]), new Dto(), new Uint8Array(1), new Map([[1, 2]]), [, 1], new Number(1)];
    for (const value of bad) expect(() => dumps({ k: value })).toThrow(TypeError);
    expect(unknownTypeCount()).toBe(bad.length);
  });

  test("a circular structure is an error, not a crash", () => {
    const a: unknown[] = [];
    a.push(a);
    expect(() => dumps(a)).toThrow(RangeError);
    const o: Record<string, unknown> = {};
    o.o = o;
    expect(() => dumps(o)).toThrow(RangeError);
  });

  test("an exception thrown while reading a value reaches the caller", () => {
    const boom = {
      get x(): never {
        throw new Error("boom");
      },
    };
    expect(() => dumps(boom)).toThrow("boom");
  });
});

describe("loads", () => {
  test("types", () => {
    const r = loads(
      '{"i":1,"big":123456789012345678901234567890,"d":1.50,"e":1E-05,"z":0.0,"s":"\\u00e9\\ud83d\\ude00","t":true,"f":false,"n":null,"a":[1,2.5]}',
    ) as any;
    expect([r.i, r.big, r.s, r.t, r.f, r.n]).toEqual([1, 123456789012345678901234567890n, "é😀", true, false, null]);
    expect([String(r.d), String(r.e), String(r.z)]).toEqual(["1.50", "0.00001", "0.0"]);
    expect(r.a[1]).toBeInstanceOf(NetDecimal);
    expect(loads("9007199254740991")).toBe(Number.MAX_SAFE_INTEGER);
    expect(loads("9007199254740993")).toBe(9007199254740993n);
    expect(loads('{"a":1.5}', { numbers: "float" })).toEqual({ a: 1.5 });
    expect(loads(new TextEncoder().encode("﻿[1]"))).toEqual([1]);
    expect(loads("[[],{}]")).toEqual([[], {}]);
  });

  test("duplicate keys keep the last value; Map keeps the order", () => {
    expect(loads('{"a":1,"b":2,"a":3}')).toEqual({ a: 3, b: 2 });
    expect([...(loads('{"10":1,"2":2,"10":3}', { objects: "map" }) as Map<string, number>)]).toEqual([
      ["10", 3],
      ["2", 2],
    ]);
  });

  test("__proto__ is an ordinary key", () => {
    const r = loads('{"__proto__":{"admin":true}}') as any;
    expect(Object.getPrototypeOf(r)).toBe(Object.prototype);
    expect(Object.keys(r)).toEqual(["__proto__"]);
    expect(r.admin).toBeUndefined();
    expect(text(r)).toBe('{"__proto__":{"admin":true}}');
  });

  test.each([
    "",
    "NaN",
    "Infinity",
    "-Infinity",
    "[NaN]",
    "[1,]",
    '{"a":1,}',
    "01",
    "1.",
    ".5",
    "+1",
    "1e",
    "[1] x",
    "'a'",
    '"\x01"',
    '"\\ud800"',
    '"\\x"',
    '"\\u12"',
    '"abc',
    "{",
    "[",
    '{"a"}',
    "{1:2}",
    "tru",
    "-",
  ])("rejects %j", (bad) => {
    expect(() => loads(bad)).toThrow(SyntaxError);
  });

  test("errors", () => {
    expect(() => loads("1e30")).toThrow(OverflowError);
    expect(() => loads("1e400", { numbers: "float" })).toThrow(OverflowError);
    expect(() => loads(new Uint8Array([0xff]))).toThrow(SyntaxError);
    expect(() => loads(1 as never)).toThrow(TypeError);
    expect(() => loads("1", { numbers: "x" as never })).toThrow(RangeError);
    expect(() => loads("1", { objects: "x" as never })).toThrow(RangeError);
    expect(() => loads("[".repeat(100_000))).toThrow(SyntaxError);
  });

  test("a decimal keeps its text through a round trip", () => {
    for (const t of ["1.50", "0.10", "0.0", "100.0", "123.4500", "-7.000"]) expect(text(loads(t))).toBe(t);
  });
});

const decimals = fc
  .tuple(fc.boolean(), fc.bigInt({ min: 0n, max: 2n ** 96n - 1n }), fc.integer({ min: 0, max: 28 }))
  .map(([neg, m, s]) => new NetDecimal(`${neg && m ? "-" : ""}${m}e-${s}`));
const leaves = fc.oneof(fc.constant(null), fc.boolean(), fc.integer(), decimals, fc.string({ unit: "grapheme" }));
const { tree } = fc.letrec((tie) => ({
  tree: fc.oneof(
    { maxDepth: 3 },
    leaves,
    fc.array(tie("tree"), { maxLength: 4 }),
    fc.dictionary(fc.string({ unit: "grapheme", maxLength: 8 }), tie("tree"), { maxKeys: 4 }),
  ),
}));

describe("properties", () => {
  test("dumps of loads of dumps is stable and valid JSON", () => {
    fc.assert(
      fc.property(tree, (value) => {
        const bytes = dumps(value);
        expect(dumps(loads(bytes)).equals(bytes)).toBe(true);
        JSON.parse(bytes.toString());
      }),
      { numRuns: 1000 },
    );
  });

  test("any string is written as JSON.parse reads it back", () => {
    fc.assert(
      fc.property(fc.string({ unit: "binary" }), (s) => {
        expect(JSON.parse(text(s))).toBe(s.toWellFormed());
      }),
      { numRuns: 2000 },
    );
  });

  test("any double round trips", () => {
    fc.assert(
      fc.property(fc.double({ noNaN: true, noDefaultInfinity: true }), (x) => {
        expect(Object.is(Number(text(new Double(x))), x)).toBe(true);
      }),
      { numRuns: 5000 },
    );
  });
});

test("shadow counts and reports differences without throwing", () => {
  const messages: string[] = [];
  setShadowLogger((m) => messages.push(m));
  resetShadowMismatchCount();
  const value = { a: d("1.50") };
  expect(shadow(Buffer.from('{"a":1.50}'), value)).toBe(true);
  expect(shadow(Buffer.from('{"a":1.5}'), value)).toBe(false);
  expect(shadow(Buffer.from("x"), new Set())).toBe(false);
  expect(shadowMismatchCount()).toBe(2);
  expect(messages[0]).toContain("difference at byte 8");
  setShadowLogger(() => {});
});
