// toString(format, { culture, dotnet }): decimal.ToString(format, provider) against the answers recorded from System.Decimal (the same file as the Python tests).
import { describe, expect, test } from "vitest";
import { FormatError, NetDecimal } from "../ts/index.ts";
import { lines } from "./helpers.ts";

function answer(text: string, format: string, culture: string, dotnet: number): string {
  try {
    return Buffer.from(new NetDecimal(text).toString(format, { culture, dotnet }), "utf8").toString("hex");
  } catch (e) {
    return e instanceof FormatError ? "ERR:Format" : "ERR:Range";
  }
}

test("30,000 formats recorded from System.Decimal", () => {
  const rows = lines("format_vectors.txt.gz");
  expect(rows).toHaveLength(30_000);
  const wrong: string[] = [];
  for (const row of rows) {
    const [text, hex, culture, nine, six, five] = row.split("|") as [string, string, string, string, string, string];
    const format = Buffer.from(hex, "hex").toString("utf8");
    for (const [dotnet, want] of [
      [9, nine],
      [11, nine],
      [6, six],
      [5, five],
    ] as const) {
      const got = answer(text, format, culture, dotnet);
      if (got !== want) wrong.push(`${text} ${JSON.stringify(format)} ${culture} dotnet ${dotnet} want ${want} got ${got}`);
    }
  }
  expect(wrong.slice(0, 5)).toEqual([]);
});

describe("toString with a format", () => {
  test.each([
    ["1234.5678", "N2", "en-US", "1,234.57"],
    ["1234.5678", "N2", "de-DE", "1.234,57"],
    ["1234.5", "C", "en-US", "$1,234.50"],
    ["-1234.5", "C", "de-DE", "-1.234,50 \u20ac"],
    ["0.256", "P1", "", "25.6 %"],
    ["1234.5678", "E3", "", "1.235E+003"],
    ["1.50", "G", "", "1.50"],
    ["1234.5678", "#,##0.00", "", "1,234.57"],
    ["-5", "0;(0)", "", "(5)"],
    ["-0.001", "F2", "", "0.00"],
  ])("%s with %j in %j", (value, format, culture, want) => {
    expect(new NetDecimal(value).toString(format, { culture })).toBe(want);
  });

  test("the default stays the text with all its decimals", () => {
    expect(new NetDecimal("1.50").toString()).toBe("1.50");
  });

  test("errors", () => {
    expect(() => new NetDecimal("1").toString("D")).toThrow(FormatError);
    expect(() => new NetDecimal("1").toString("F2000000")).toThrow(RangeError);
    expect(() => new NetDecimal("1").toString("N2", { culture: "xx-YY" })).toThrow(RangeError);
    expect(() => new NetDecimal("1").toString(5 as never)).toThrow(TypeError);
  });

  test("dotnet 6 refuses R, dotnet 5 reads F100 as a custom format", () => {
    expect(new NetDecimal("1.5").toString("R")).toBe("1.5");
    expect(() => new NetDecimal("1.5").toString("R", { dotnet: 6 })).toThrow(FormatError);
    expect(new NetDecimal("1.5").toString("F100", { dotnet: 5 })).toBe("F102");
  });
});
