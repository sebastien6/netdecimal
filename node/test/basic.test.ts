import { inspect } from "node:util";
import * as fc from "fast-check";
import { describe, expect, test } from "vitest";
import { DivideByZeroError, dot, FormatError, MAX_VALUE, MIN_VALUE, MidpointRounding, mean, NetDecimal, OverflowError, total } from "../ts/index.ts";

const make = (n: bigint, scale: number) => new NetDecimal(scale ? `${n}e-${scale}` : n);
const digits = fc.bigInt({ min: -(10n ** 20n), max: 10n ** 20n });
const small = fc.bigInt({ min: -(10n ** 12n), max: 10n ** 12n });
const scales = fc.integer({ min: 0, max: 10 });
const str = (v: unknown) => String(v);

describe("values", () => {
  test("scale is kept", () => {
    expect(str(new NetDecimal("1.50").mul(2))).toBe("3.00");
    expect(str(new NetDecimal("1.50").add(new NetDecimal("2.5")))).toBe("4.00");
    expect(new NetDecimal("1.50").scale).toBe(2);
  });

  test("constructor accepts each operand type", () => {
    expect(str(new NetDecimal())).toBe("0");
    expect(str(new NetDecimal(-5))).toBe("-5");
    expect(str(new NetDecimal(-0))).toBe("0");
    expect(str(new NetDecimal(10n ** 28n))).toBe("10000000000000000000000000000");
    expect(str(new NetDecimal(new NetDecimal("7.10")))).toBe("7.10");
  });

  test("what would lose digits is refused", () => {
    for (const bad of [0.1, Number.MAX_SAFE_INTEGER + 2, Number.NaN, Infinity]) expect(() => new NetDecimal(bad)).toThrow(TypeError);
    for (const bad of [true, null, {}, []]) expect(() => new NetDecimal(bad as never)).toThrow(TypeError);
    expect(() => new NetDecimal("abc")).toThrow(FormatError);
    expect(() => new NetDecimal(2n ** 96n)).toThrow(OverflowError);
    expect(() => new NetDecimal("1e30")).toThrow(OverflowError);
  });

  test("operators fail loudly instead of concatenating or comparing text", () => {
    const a = new NetDecimal("1.5") as any;
    expect(() => a + a).toThrow(TypeError);
    expect(() => a < 2).toThrow(TypeError);
    expect(() => Number(a)).toThrow(TypeError);
    expect(`${a}`).toBe("1.5");
    expect(JSON.stringify({ a })).toBe('{"a":"1.5"}');
    expect(inspect(a)).toBe("NetDecimal('1.5')");
  });

  test("overflow and division by zero", () => {
    expect(() => MAX_VALUE.add(1)).toThrow(OverflowError);
    expect(() => MIN_VALUE.sub(1)).toThrow(OverflowError);
    expect(() => new NetDecimal(1).div(0)).toThrow(DivideByZeroError);
    expect(() => new NetDecimal(1).rem(0)).toThrow(DivideByZeroError);
    expect(() => total([MAX_VALUE, 1])).toThrow(OverflowError);
  });

  test("rounding", () => {
    expect(str(new NetDecimal("2.5").round(0))).toBe("2");
    expect(str(new NetDecimal("2.5").round(0, MidpointRounding.AwayFromZero))).toBe("3");
    expect(str(new NetDecimal("-0.5").truncate())).toBe("0");
    expect(str(new NetDecimal("-1.5").floor())).toBe("-2");
    expect(str(new NetDecimal("1.5").ceiling())).toBe("2");
    for (const bad of [-1, 29, 1.5]) expect(() => new NetDecimal(1).round(bad)).toThrow(RangeError);
  });

  test("division scale", () => {
    expect(str(new NetDecimal(1).div(3))).toBe("0.3333333333333333333333333333");
    expect(str(new NetDecimal("4.00").div(2))).toBe("2.00");
  });

  test("sign", () => {
    expect(str(new NetDecimal("-1.50").abs())).toBe("1.50");
    expect(str(new NetDecimal("1.50").abs())).toBe("1.50");
    expect(str(new NetDecimal("1.50").neg())).toBe("-1.50");
    expect(new NetDecimal("0.00").isZero()).toBe(true);
    expect(new NetDecimal("0.01").isZero()).toBe(false);
  });

  test("comparison is by value", () => {
    const a = new NetDecimal("1.50");
    expect(a.equals("1.5")).toBe(true);
    expect(a.equals("x")).toBe(false);
    expect(a.equals(1.5)).toBe(false);
    expect([a.lt(2), a.le("1.5"), a.gt(1), a.ge(2n), a.compareTo("1.500")]).toEqual([true, true, true, false, 0]);
    expect(() => a.lt({} as never)).toThrow(TypeError);
    expect(a.hashKey()).toBe(new NetDecimal("1.5").hashKey());
    expect(new NetDecimal("100").hashKey()).toBe("100");
    expect(new NetDecimal("-0.00").hashKey()).toBe("0");
  });

  test("fromSingle", () => {
    expect(str(NetDecimal.fromSingle(0.1))).toBe("0.1"); // a double is narrowed to 32 bits, then rounded to 7 digits
    expect(str(NetDecimal.fromSingle(1 / 3))).toBe("0.3333333");
    expect(str(NetDecimal.fromSingle(16777216))).toBe("16777220");
    expect(str(NetDecimal.fromSingle(0.1, { dotnet: 10 }))).toBe("0.1");
    expect(str(NetDecimal.fromSingle(0.1, { dotnet: 11 }))).toBe("0.100000001490116119384765625");
    expect(str(NetDecimal.fromSingle(12n))).toBe("12");
    for (const bad of [Number.NaN, Infinity, 3.5e38, 1e300, 10n ** 400n]) expect(() => NetDecimal.fromSingle(bad)).toThrow(OverflowError);
    expect(() => NetDecimal.fromSingle("1" as never)).toThrow(TypeError);
    expect(() => NetDecimal.fromSingle(1, { dotnet: 9.5 })).toThrow(TypeError);
    expect(() => NetDecimal.fromSingle(1, { dotnet: 0 })).toThrow(RangeError);
  });

  test("fromDouble", () => {
    expect(str(NetDecimal.fromDouble(0.1))).toBe("0.1");
    expect(str(NetDecimal.fromDouble(1 / 3, { dotnet: 8 }))).toBe("0.333333333333333");
    expect(str(NetDecimal.fromDouble(0.1, { dotnet: 10 }))).toBe("0.1"); // .NET 10 still does the 15-digit cast
    expect(str(NetDecimal.fromDouble(0.1, { dotnet: 11 }))).toBe("0.1000000000000000055511151231");
    expect(str(NetDecimal.fromDouble(12n))).toBe("12");
    for (const bad of [Number.NaN, Infinity, 1e29, 10n ** 400n]) expect(() => NetDecimal.fromDouble(bad)).toThrow(OverflowError);
    expect(() => NetDecimal.fromDouble("1" as never)).toThrow(TypeError);
    expect(() => NetDecimal.fromDouble(1, { dotnet: 9.5 })).toThrow(TypeError);
    expect(() => NetDecimal.fromDouble(1, { dotnet: 0 })).toThrow(RangeError);
  });

  test("batch functions", () => {
    expect(str(total([]))).toBe("0");
    expect(str(mean(["1", "2"]))).toBe("1.5");
    expect(str(dot(["2", "3"], ["4", "5"]))).toBe("23");
    expect(() => mean([])).toThrow(RangeError);
    expect(() => dot(["1"], ["1", "2"])).toThrow(RangeError);
  });
});

describe("properties", () => {
  test("text round trip", () => {
    fc.assert(
      fc.property(digits, scales, (n, s) => {
        const x = make(n, s);
        const back = new NetDecimal(x.toString());
        expect(back.equals(x)).toBe(true);
        expect(back.scale).toBe(x.scale);
      }),
      { numRuns: 1000 },
    );
  });

  test("addition commutes, the scale is the larger one", () => {
    fc.assert(
      fc.property(small, scales, small, scales, (n1, s1, n2, s2) => {
        const a = make(n1, s1);
        const b = make(n2, s2);
        expect(a.add(b).bits).toBe(b.add(a).bits);
        expect(a.add(b).scale).toBe(Math.max(a.scale, b.scale));
      }),
      { numRuns: 1000 },
    );
  });

  test("a sum never gains a decimal", () => {
    fc.assert(
      fc.property(digits, scales, digits, scales, (n1, s1, n2, s2) => {
        const a = make(n1, s1);
        const b = make(n2, s2);
        expect(a.add(b).scale).toBeLessThanOrEqual(Math.max(a.scale, b.scale));
      }),
      { numRuns: 1000 },
    );
  });

  test("total, mean and dot equal the loops", () => {
    fc.assert(
      fc.property(fc.array(fc.tuple(small, scales), { maxLength: 40 }), (items) => {
        const values = items.map(([n, s]) => make(n, s).toString());
        const sum = values.reduce((acc, v) => acc.add(v), new NetDecimal(0));
        expect(str(total(values))).toBe(str(sum));
        if (values.length) {
          expect(str(mean(values))).toBe(str(sum.div(values.length)));
          const products = values.reduce((acc, v) => acc.add(new NetDecimal(v).mul(v)), new NetDecimal(0));
          expect(str(dot(values, values))).toBe(str(products));
        }
      }),
    );
  });
});
