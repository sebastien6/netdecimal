import { readFileSync } from "node:fs";
import { gunzipSync } from "node:zlib";
import { DivideByZeroError, FormatError, type MidpointRounding, NetDecimal, OverflowError } from "../ts/index.ts";
import { Double, NetDate, NetDateTime } from "../ts/wire.ts";

export function lines(name: string): string[] {
  const text = gunzipSync(readFileSync(new URL(`../../testdata/dotnet/${name}`, import.meta.url))).toString();
  return text.split("\n").filter((l) => l !== "" && !l.startsWith("#"));
}

/** One "op|a|b|dp|mode" operation of the recorded vectors, errors written as the .NET oracle writes them. */
export function evaluate(line: string): string {
  const [op, a, b, dp, mode] = line.split("|") as [string, string, string, string, string];
  try {
    const x = new NetDecimal(a || "0");
    const y = new NetDecimal(b || "0");
    switch (op) {
      case "parse":
        return x.toString();
      case "add":
        return x.add(y).toString();
      case "sub":
        return x.sub(y).toString();
      case "mul":
        return x.mul(y).toString();
      case "div":
        return x.div(y).toString();
      case "rem":
        return x.rem(y).toString();
      case "round":
        return x.round(Number(dp), mode as MidpointRounding).toString();
      case "trunc":
        return x.truncate().toString();
      case "floor":
        return x.floor().toString();
      case "ceil":
        return x.ceiling().toString();
      default:
        throw new Error(`unknown operation ${op}`);
    }
  } catch (error) {
    if (error instanceof OverflowError) return "ERR:overflow";
    if (error instanceof DivideByZeroError) return "ERR:div0";
    if (error instanceof FormatError) return "ERR:format";
    throw error;
  }
}

export function doubleFromHex(hex: string): number {
  return Buffer.from(hex.padStart(16, "0"), "hex").readDoubleBE(0);
}

const utf16 = (units: number[]): string => String.fromCharCode(...units);

/** The JavaScript value of a tagged tree of the .NET oracle of netdecimal-bench (objects become Map, which keeps the order of "2" and "10"). */
export function build(t: any[]): unknown {
  switch (t[0]) {
    case "n":
      return null;
    case "b":
      return t[1];
    case "i": {
      const big = BigInt(t[1]);
      return big >= -9007199254740991n && big <= 9007199254740991n ? Number(big) : big;
    }
    case "f":
      return new Double(doubleFromHex(t[1]));
    case "d":
      return new NetDecimal(t[1]);
    case "s":
      return utf16(t[1]);
    case "day":
    case "do":
      return new NetDate(t[1], t[2], t[3]);
    case "t":
    case "to": {
      const [, year, month, day, hour, minute, second, ticks, off] = t;
      return new NetDateTime({ year, month, day, hour, minute, second, ticks, offset: off === 0 ? "Z" : off });
    }
    case "a":
      return t[1].map(build);
    case "o":
      return new Map(t[1].map(([k, v]: [number[], any[]]) => [utf16(k), build(v)]));
    default:
      throw new Error(`unknown tag ${t[0]}`);
  }
}
