// parse / tryParse with NumberStyles and a culture, against the answers recorded from System.Decimal (the same file as the Python tests).
import { describe, expect, test } from "vitest";
import { FormatError, NetDecimal, NumberStyles, OverflowError } from "../ts/index.ts";
import { lines } from "./helpers.ts";

function answer(text: string, styles: number, culture: string, dotnet: number): string {
  try {
    return NetDecimal.parse(text, { styles, culture, dotnet }).getBits().join(",");
  } catch (e) {
    if (e instanceof OverflowError) return "ERR:Overflow";
    if (e instanceof FormatError) return "ERR:Format";
    if (e instanceof RangeError) return "ERR:Argument";
    throw e;
  }
}

/** Equal, or the one known difference: .NET keeps the sign of a zero ("-0"), this type has none. */
function same(want: string, got: string): boolean {
  if (want === got) return true;
  const w = want.split(",");
  return w.length === 4 && w[0] === "0" && w[1] === "0" && w[2] === "0" && Number(w[3]) < 0 && got === `0,0,0,${Number(w[3]) & 0x7fffffff}`;
}

test("parse with styles and cultures recorded from System.Decimal", () => {
  const rows = lines("parse_styles_vectors.txt.gz");
  expect(rows.length).toBeGreaterThanOrEqual(30_000);
  const wrong: string[] = [];
  for (const row of rows) {
    const [hex, styles, culture, want9, want11] = row.split("|") as [string, string, string, string, string];
    const text = Buffer.from(hex, "hex").toString("utf8");
    for (const [dotnet, want] of [
      [9, want9],
      [11, want11],
    ] as const) {
      const got = answer(text, Number(styles), culture, dotnet);
      if (!same(want, got)) wrong.push(`${JSON.stringify(text)} ${styles} ${culture} dotnet ${dotnet} want ${want} got ${got}`);
    }
  }
  expect(wrong.slice(0, 5)).toEqual([]);
});

describe("parse with styles", () => {
  test.each([
    ["(1.5)", NumberStyles.AllowParentheses | NumberStyles.AllowDecimalPoint, "", "-1.5"],
    ["1e3", NumberStyles.Float, "", "1000"],
    ["$1,234.50", NumberStyles.Currency, "en-US", "1234.50"],
    ["1.234,5", NumberStyles.Number, "de-DE", "1234.5"],
    ["1\u202f234,5", NumberStyles.Number, "fr-FR", "1234.5"],
    ["\uffe51,234", NumberStyles.Currency, "ja-JP", "1234"],
    ["12", NumberStyles.None, "", "12"],
  ])("accepts %j", (text, styles, culture, want) => {
    expect(NetDecimal.parse(text, { styles, culture }).toString()).toBe(want);
    expect(NetDecimal.tryParse(text, { styles, culture })?.toString()).toBe(want);
  });

  test("refuses what the styles do not allow", () => {
    expect(NetDecimal.tryParse(" 1", { styles: NumberStyles.None })).toBeNull();
    expect(() => NetDecimal.parse("1.5", { styles: NumberStyles.Integer })).toThrow(FormatError);
  });

  test("OverflowError for a value that does not fit", () => {
    expect(() => NetDecimal.parse("79228162514264337593543950336")).toThrow(OverflowError);
    expect(NetDecimal.tryParse("79228162514264337593543950336")).toBeNull();
  });

  test("RangeError for styles a decimal refuses and for an unknown culture", () => {
    for (const styles of [0x200, 0x400]) expect(() => NetDecimal.tryParse("1", { styles })).toThrow(RangeError);
    expect(() => NetDecimal.tryParse("1", { culture: "xx-YY" })).toThrow(RangeError);
  });

  test("dotnet 11 treats the spaces alike", () => {
    const options = { styles: NumberStyles.Number, culture: "fr-FR" };
    expect(NetDecimal.tryParse("1\u00a0234,5", { ...options, dotnet: 9 })).toBeNull();
    expect(NetDecimal.tryParse("1\u00a0234,5", { ...options, dotnet: 11 })?.toString()).toBe("1234.5");
  });
});
