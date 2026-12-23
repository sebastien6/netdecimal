// Sign, predicates, min and max, against the answers recorded from System.Decimal (.NET 8, checked on 3.1 and 5 to 11): the same file as the Python tests.
import { describe, expect, test } from "vitest";
import { MAX_VALUE, MIN_VALUE, MINUS_ONE, NetDecimal, ONE, ZERO } from "../ts/index.ts";
import { lines } from "./helpers.ts";

const yes = (b: boolean): string => (b ? "true" : "false");

function answer(name: string, args: string[]): string {
  const [a = "", b = "", c = ""] = args;
  try {
    switch (name) {
      case "Sign":
        return String(new NetDecimal(a).sign());
      case "IsInteger":
        return yes(new NetDecimal(a).isInteger());
      case "IsNegative":
        return yes(new NetDecimal(a).isNegative());
      case "IsPositive":
        return yes(new NetDecimal(a).isPositive());
      case "IsEvenInteger":
        return yes(new NetDecimal(a).isEvenInteger());
      case "IsOddInteger":
        return yes(new NetDecimal(a).isOddInteger());
      case "IsCanonical":
        return yes(new NetDecimal(a).isCanonical());
      case "Min":
        return NetDecimal.min(a, b).toString();
      case "Max":
        return NetDecimal.max(a, b).toString();
      case "MinMagnitude":
        return NetDecimal.minMagnitude(a, b).toString();
      case "MaxMagnitude":
        return NetDecimal.maxMagnitude(a, b).toString();
      case "CopySign":
        return new NetDecimal(a).copySign(b).toString();
      case "Clamp":
        return new NetDecimal(a).clamp(b, c).toString();
    }
  } catch (error) {
    if (error instanceof RangeError) return "ERR:arg";
    throw error;
  }
  throw new Error(name);
}

test("members recorded from System.Decimal", () => {
  const rows = lines("member_vectors.txt.gz");
  expect(rows.length).toBeGreaterThan(60_000);
  const wrong: string[] = [];
  for (const row of rows) {
    const [name, ...rest] = row.split("|") as [string, ...string[]];
    const want = rest.pop() as string;
    const got = answer(name, rest);
    if (got !== want) wrong.push(`${name} ${rest.join(" ")} want ${want} got ${got}`);
  }
  expect(wrong.slice(0, 5)).toEqual([]);
});

describe("members", () => {
  test("constants and sign", () => {
    expect([ZERO, ONE, MINUS_ONE].map(String)).toEqual(["0", "1", "-1"]);
    expect([new NetDecimal("5").sign(), new NetDecimal("-0.5").sign(), new NetDecimal("0.00").sign()]).toEqual([1, -1, 0]);
    expect([MAX_VALUE.sign(), MIN_VALUE.sign()]).toEqual([1, -1]);
  });

  test("a tie returns the operand .NET picks, which the scale shows", () => {
    expect(String(NetDecimal.min("1.0", "1.00"))).toBe("1.00");
    expect(String(NetDecimal.max("1.0", "1.00"))).toBe("1.0");
    expect(String(NetDecimal.maxMagnitude("1.0", "-1.00"))).toBe("1.0");
    expect(String(NetDecimal.minMagnitude("1.0", "-1.00"))).toBe("-1.00");
  });

  test("clamp", () => {
    expect(String(new NetDecimal("5.00").clamp("3.0", "3.00"))).toBe("3.00");
    expect(String(new NetDecimal("0.50").clamp(0, 1))).toBe("0.50");
    expect(() => ONE.clamp(3, 1)).toThrow(RangeError);
  });

  test("predicates", () => {
    expect(["1", "1.00", "1.5"].map((t) => new NetDecimal(t).isInteger())).toEqual([true, true, false]);
    expect(["0", "2.0", "3"].map((t) => new NetDecimal(t).isEvenInteger())).toEqual([true, true, false]);
    expect(["1", "-3.00", "0"].map((t) => new NetDecimal(t).isOddInteger())).toEqual([true, true, false]);
    expect(["1", "10", "1.5", "1.0", "0.00"].map((t) => new NetDecimal(t).isCanonical())).toEqual([true, true, true, false, false]);
    expect([ZERO.isNegative(), ZERO.isPositive(), MINUS_ONE.isNegative()]).toEqual([false, true, true]);
  });

  test("copySign has no negative zero", () => {
    expect(String(new NetDecimal("5.0").copySign(-1))).toBe("-5.0");
    expect(String(ZERO.copySign(-1))).toBe("0");
  });
});
