// The TypeScript package's answers for the inputs of the .NET oracles, one line per input (build node/ first).
//   node eval.mjs arithmetic|double|single|convert|members|bits|parse|styles|format|json < inputs > answers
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
      case "round": return x.round(Number(dp), mode).toString();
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

const singleOf = (hexBits) => Buffer.from(hexBits, "hex").readFloatBE(0);

function single(line) {
  try {
    const value = NetDecimal.fromSingle(singleOf(line.split("|")[1]), { dotnet: Number(process.env.PARITY_DOTNET ?? 9) });
    return `${value}|${value.scale}`;
  } catch (error) {
    if (error instanceof OverflowError) return "ERR:overflow";
    throw error;
  }
}

const hex = (bits, width) => bits.toString(16).padStart(width, "0");

function convert(line) {
  const [, kind, text] = line.split("|");
  const d = new NetDecimal(text);
  const dotnet = Number(process.env.PARITY_DOTNET ?? 9);
  try {
    switch (kind) {
      case "byte": return String(d.toByte());
      case "sbyte": return String(d.toSByte());
      case "i16": return String(d.toInt16());
      case "u16": return String(d.toUInt16());
      case "i32": return String(d.toInt32());
      case "u32": return String(d.toUInt32());
      case "i64": return String(d.toInt64());
      case "u64": return String(d.toUInt64());
      case "cvt32": return String(d.round(0).toInt32()); // Convert.ToInt32 rounds to even, the cast truncates
      case "f64": {
        const view = new DataView(new ArrayBuffer(8));
        view.setFloat64(0, d.toDouble({ dotnet }));
        return hex(view.getBigUint64(0), 16);
      }
      default: {
        const view = new DataView(new ArrayBuffer(4));
        view.setFloat32(0, d.toSingle({ dotnet }));
        return hex(BigInt(view.getUint32(0)), 8);
      }
    }
  } catch (error) {
    if (error instanceof OverflowError) return "ERR:overflow";
    throw error;
  }
}

function bits(line) {
  const [op, ...a] = line.split("|");
  try {
    if (op === "bits") return new NetDecimal(a[0]).getBits().join("|");
    if (op === "frombits") return NetDecimal.fromInts(a.map(Number)).getBits().join("|");
    return NetDecimal.fromParts(Number(a[0]), Number(a[1]), Number(a[2]), a[3] === "1", Number(a[4])).getBits().join("|");
  } catch (error) {
    if (error instanceof RangeError && !(error instanceof OverflowError)) return op === "frombits" ? "ERR:arg" : "ERR:range";
    throw error;
  }
}

function parse(line) {
  const d = NetDecimal.tryParse(Buffer.from(line.split("|")[1], "hex").toString("utf8"));
  return d === null ? "false" : d.getBits().join("|");
}

function styles(line) {
  const [, hex, flags, culture] = line.split("|");
  try {
    const d = NetDecimal.parse(Buffer.from(hex, "hex").toString("utf8"), { styles: Number(flags), culture, dotnet: Number(process.env.PARITY_DOTNET ?? 9) });
    return d.getBits().join("|");
  } catch (error) {
    if (error instanceof OverflowError) return "ERR:Overflow";
    if (error instanceof FormatError) return "ERR:Format";
    if (error instanceof RangeError) return "ERR:Argument";
    throw error;
  }
}

function format(line) {
  const [, text, hex, culture] = line.split("|");
  try {
    return Buffer.from(new NetDecimal(text).toString(Buffer.from(hex, "hex").toString("utf8"), { culture, dotnet: Number(process.env.PARITY_DOTNET ?? 9) }), "utf8").toString("hex");
  } catch (error) {
    if (error instanceof FormatError) return "ERR:Format";
    if (error instanceof RangeError) return "ERR:Range";
    throw error;
  }
}

const yes = (b) => (b ? "true" : "false");

function members(line) {
  const [, name, a, b, c] = line.split("|");
  try {
    switch (name) {
      case "Sign": return String(new NetDecimal(a).sign());
      case "IsInteger": return yes(new NetDecimal(a).isInteger());
      case "IsNegative": return yes(new NetDecimal(a).isNegative());
      case "IsPositive": return yes(new NetDecimal(a).isPositive());
      case "IsEvenInteger": return yes(new NetDecimal(a).isEvenInteger());
      case "IsOddInteger": return yes(new NetDecimal(a).isOddInteger());
      case "IsCanonical": return yes(new NetDecimal(a).isCanonical());
      case "Min": return NetDecimal.min(a, b).toString();
      case "Max": return NetDecimal.max(a, b).toString();
      case "MinMagnitude": return NetDecimal.minMagnitude(a, b).toString();
      case "MaxMagnitude": return NetDecimal.maxMagnitude(a, b).toString();
      case "CopySign": return new NetDecimal(a).copySign(b).toString();
      default: return new NetDecimal(a).clamp(b, c).toString();
    }
  } catch (error) {
    if (error instanceof RangeError) return "ERR:arg";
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

const answer = { arithmetic, double, single, convert, members, bits, parse, styles, format, json }[process.argv[2]];
let out = [];
for await (const line of createInterface({ input: process.stdin, crlfDelay: Infinity })) {
  out.push(answer(line));
  if (out.length === 10_000) {
    if (!process.stdout.write(`${out.join("\n")}\n`)) await new Promise((done) => process.stdout.once("drain", done));
    out = [];
  }
}
if (out.length) process.stdout.write(`${out.join("\n")}\n`);
