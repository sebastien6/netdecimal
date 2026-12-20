// The TypeScript package's answers for the inputs of the .NET oracles, one line per input (build node/ first).
//   node eval.mjs arithmetic|double|json < inputs > answers
import { createInterface } from "node:readline";
import { DivideByZeroError, FormatError, MidpointRounding, NetDecimal, OverflowError } from "../../node/dist/index.js";
import { Double, dumps, NetDate, NetDateTime } from "../../node/dist/wire.js";

function arithmetic(line) {
  const [op, a, b, dp, mode] = line.split("|");
  try {
    const x = new NetDecimal(a || "0");
    const y = new NetDecimal(b || "0");
    switch (op) {
      case "parse": return x.toString();
      case "add": return x.add(y).toString();
      case "sub": return x.sub(y).toString();
      case "mul": return x.mul(y).toString();
      case "div": return x.div(y).toString();
      case "rem": return x.rem(y).toString();
      case "round": return x.round(Number(dp), mode === "away" ? MidpointRounding.AwayFromZero : MidpointRounding.ToEven).toString();
      case "trunc": return x.truncate().toString();
      case "floor": return x.floor().toString();
      case "ceil": return x.ceiling().toString();
      default: throw new Error(`unknown operation ${op}`);
    }
  } catch (error) {
    if (error instanceof OverflowError) return "ERR:overflow";
    if (error instanceof DivideByZeroError) return "ERR:div0";
    if (error instanceof FormatError) return "ERR:format";
    throw error;
  }
}

const doubleOf = (hex) => Buffer.from(hex, "hex").readDoubleBE(0);

function double(line) {
  try {
    const value = NetDecimal.fromDouble(doubleOf(line.split("|")[1]), { dotnet: Number(process.env.PARITY_DOTNET ?? 9) });
    return `${value}|${value.scale}`;
  } catch (error) {
    if (error instanceof OverflowError) return "ERR:overflow";
    throw error;
  }
}

const utf16 = (units) => String.fromCharCode(...units);

function build(t) {
  switch (t[0]) {
    case "n": return null;
    case "b": return t[1];
    case "i": {
      const big = BigInt(t[1]);
      return big >= -9007199254740991n && big <= 9007199254740991n ? Number(big) : big;
    }
    case "f": return new Double(doubleOf(t[1]));
    case "d": return new NetDecimal(t[1]);
    case "s": return utf16(t[1]);
    case "day": return new NetDate(t[1], t[2], t[3]);
    case "t": {
      const [, year, month, day, hour, minute, second, ticks, off] = t;
      return new NetDateTime({ year, month, day, hour, minute, second, ticks, offset: off === 0 ? "Z" : off });
    }
    case "a": return t[1].map(build);
    default: return new Map(t[1].map(([k, v]) => [utf16(k), build(v)]));
  }
}

const json = (line) => dumps(build(JSON.parse(line))).toString("base64");

const answer = { arithmetic, double, json }[process.argv[2]];
let out = [];
for await (const line of createInterface({ input: process.stdin, crlfDelay: Infinity })) {
  out.push(answer(line));
  if (out.length === 10_000) {
    if (!process.stdout.write(`${out.join("\n")}\n`)) await new Promise((done) => process.stdout.once("drain", done));
    out = [];
  }
}
if (out.length) process.stdout.write(`${out.join("\n")}\n`);
