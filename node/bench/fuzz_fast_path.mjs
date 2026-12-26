// Compares the TypeScript fast paths of NetDecimal with the native (Rust) answers on seeded random operands.
//   node node/bench/fuzz_fast_path.mjs [cases=1000000] [seed=1]     (after `pnpm build`; prints the first differences and a count)
import { NetDecimal } from "../dist/index.js";
import * as native from "../native/index.js";

let seed = Number(process.argv[3] ?? 1);
const rnd = () => {
  seed = (seed * 1664525 + 1013904223) >>> 0;
  return seed / 4294967296;
};
const ri = (n) => Math.floor(rnd() * n);
const EDGE = [
  0n,
  1n,
  2n,
  5n,
  9n,
  10n,
  99n,
  100n,
  2n ** 26n,
  2n ** 26n + 1n,
  2n ** 31n,
  2n ** 32n,
  2n ** 52n,
  2n ** 53n - 1n,
  2n ** 53n,
  2n ** 53n + 1n,
  10n ** 15n,
  10n ** 15n - 1n,
  10n ** 16n,
  2n ** 64n,
  2n ** 96n - 1n,
];
function operand() {
  const k = rnd();
  let m;
  if (k < 0.25) m = EDGE[ri(EDGE.length)] + BigInt(ri(3) - 1) * (rnd() < 0.3 ? 1n : 0n);
  else if (k < 0.5) m = BigInt(ri(1e6));
  else if (k < 0.8) m = BigInt(Math.floor(rnd() * 2 ** (20 + ri(34))));
  else m = BigInt(Math.floor(rnd() * 2 ** (1 + ri(53)))) * BigInt(Math.floor(rnd() * 2 ** ri(44)));
  if (m < 0n) m = 0n;
  if (m >= 2n ** 96n) m = 2n ** 96n - 1n;
  const s = [0, 0, 1, 2, 2, 3, 6, 10, 15, 16, 20, 28, ri(29)][ri(13)];
  let d = m.toString();
  if (s) {
    d = d.padStart(s + 1, "0");
    d = `${d.slice(0, -s)}.${d.slice(-s)}`;
  }
  return (rnd() < 0.4 && m !== 0n ? "-" : "") + d;
}
const nat = (t) => native.parse(t);
const show = (bits) => native.format(bits);
function _attempt(f) {
  try {
    return f();
  } catch (e) {
    return `ERR:${e?.constructor?.name ?? e}`;
  }
}
function errName(f) {
  try {
    return String(f());
  } catch (_e) {
    return "ERR";
  }
}
const N = Number(process.argv[2] ?? 1e6);
let bad = 0;
const modes = ["even", "away", "zero", "down", "up"];
for (let i = 0; i < N; i++) {
  const a = operand(),
    b = operand();
  const x = new NetDecimal(a),
    y = new NetDecimal(b);
  const checks = [
    ["add", () => x.add(y).toString(), () => show(native.add(nat(a), nat(b)))],
    ["sub", () => x.sub(y).toString(), () => show(native.sub(nat(a), nat(b)))],
    ["mul", () => x.mul(y).toString(), () => show(native.mul(nat(a), nat(b)))],
    ["div", () => x.div(y).toString(), () => show(native.div(nat(a), nat(b)))],
    ["div.bits", () => String(x.div(y).bits), () => String(native.div(nat(a), nat(b)))],
    [
      "div.scale/sign",
      () => `${x.div(y).scale}${x.div(y).sign()}${x.div(y).isNegative()}${x.div(y).isZero()}`,
      () => {
        const q = native.div(nat(a), nat(b));
        return `${Number((q >> 96n) & 0xffn)}${native.sign(q)}${native.test(q, 1)}${(q & (2n ** 96n - 1n)) === 0n}`;
      },
    ],
    ["div.add", () => x.div(y).add(y).toString(), () => show(native.add(native.div(nat(a), nat(b)), nat(b)))],
    ["div.mul", () => x.div(y).mul(y).toString(), () => show(native.mul(native.div(nat(a), nat(b)), nat(b)))],
    ["div.round2", () => x.div(y).round(2).toString(), () => show(native.round(native.div(nat(a), nat(b)), 2, 0))],
    ["div.div", () => x.div(y).div(y).toString(), () => show(native.div(native.div(nat(a), nat(b)), nat(b)))],
    ["div.neg", () => x.div(y).neg().toString(), () => show(native.negate(native.div(nat(a), nat(b))))],
    ["new(div)", () => new NetDecimal(x.div(y)).toString(), () => show(native.div(nat(a), nat(b)))],
    ["rem", () => x.rem(y).toString(), () => show(native.rem(nat(a), nat(b)))],
    ["cmp", () => x.compareTo(y), () => native.compare(nat(a), nat(b))],
    ["eq", () => x.equals(y), () => native.compare(nat(a), nat(b)) === 0],
    ["neg", () => x.neg().toString(), () => show(native.negate(nat(a)))],
    ["abs", () => x.abs().toString(), () => show(native.compare(nat(a), nat("0")) < 0 ? native.negate(nat(a)) : nat(a))],
    ["sign", () => x.sign(), () => native.sign(nat(a))],
    ["str", () => x.toString(), () => show(nat(a))],
    ["scale", () => x.scale, () => Number((nat(a) >> 96n) & 0xffn)],
    ["bits", () => x.bits, () => nat(a)],
    ["isneg", () => x.isNegative(), () => native.test(nat(a), 1)],
    ["trunc", () => x.truncate().toString(), () => show(native.integral(nat(a), 0))],
    ["floor", () => x.floor().toString(), () => show(native.integral(nat(a), 1))],
    ["ceil", () => x.ceiling().toString(), () => show(native.integral(nat(a), 2))],
  ];
  const dp = ri(29),
    mi = ri(5);
  checks.push(["round", () => x.round(dp, modes[mi]).toString(), () => show(native.round(nat(a), dp, mi))]);
  const pm = () => native.mul(nat(a), nat(b));
  checks.push(["mulrnd", () => x.mul(y).round(dp, modes[mi]).toString(), () => show(native.round(pm(), dp, mi))]);
  checks.push(["mulrnd.bits", () => String(x.mul(y).round(dp, modes[mi]).bits), () => String(native.round(pm(), dp, mi))]);
  checks.push(["mulrnd.add", () => x.mul(y).round(dp, modes[mi]).add(y).toString(), () => show(native.add(native.round(pm(), dp, mi), nat(b)))]);
  checks.push([
    "mulrnd.sign",
    () => `${x.mul(y).round(dp, modes[mi]).sign()}${x.mul(y).round(dp, modes[mi]).scale}${x.mul(y).round(dp, modes[mi]).isNegative()}`,
    () => {
      const q = native.round(pm(), dp, mi);
      return `${native.sign(q)}${Number((q >> 96n) & 0xffn)}${native.test(q, 1)}`;
    },
  ]);
  checks.push(["mulstr", () => x.mul(y).toString(), () => show(pm())]);
  checks.push(["mulscale", () => x.mul(y).scale, () => Number((pm() >> 96n) & 0xffn)]);
  checks.push([
    "mulsign",
    () => `${x.mul(y).sign()}${x.mul(y).isNegative()}${x.mul(y).isZero()}`,
    () => `${native.sign(pm())}${native.test(pm(), 1)}${native.sign(pm()) === 0}`,
  ]);
  checks.push(["muladd", () => x.mul(y).add(y).toString(), () => show(native.add(pm(), nat(b)))]);
  checks.push(["mulcmp", () => x.mul(y).compareTo(x), () => native.compare(pm(), nat(a))]);
  checks.push(["mulneg", () => x.mul(y).neg().toString(), () => show(native.negate(pm()))]);
  checks.push(["mulfloor", () => x.mul(y).floor().toString(), () => show(native.integral(pm(), 1))]);
  checks.push(["mulcopy", () => new NetDecimal(x.mul(y)).toString(), () => show(pm())]);
  checks.push(["mulround", () => x.mul(y).round(2).toString(), () => show(native.round(native.mul(nat(a), nat(b)), 2, 0))]);
  // the members that read a value through its bits, and the text the constructor reads
  const c = operand();
  const nc = nat(c);
  const z = new NetDecimal(c);
  const picks = [
    ["min", 0],
    ["max", 1],
    ["minMagnitude", 2],
    ["maxMagnitude", 3],
    ["copySign", 4],
  ];
  for (const [name, k] of picks) {
    const call = [
      () => NetDecimal.min(x, y),
      () => NetDecimal.max(x, y),
      () => NetDecimal.minMagnitude(x, y),
      () => NetDecimal.maxMagnitude(x, y),
      () => x.copySign(y),
    ][k];
    checks.push([name, () => call().toString(), () => show(native.pick(k, nat(a), nat(b)))]);
  }
  checks.push(["clamp", () => x.clamp(y, z).toString(), () => show(native.clamp(nat(a), nat(b), nc))]);
  checks.push(["clamp(mul)", () => x.mul(y).clamp(y, z).toString(), () => show(native.clamp(pm(), nat(b), nc))]);
  for (let kind = 0; kind < 6; kind++) {
    checks.push([
      `test${kind}`,
      () => [x.isInteger, x.isNegative, x.isPositive, x.isEvenInteger, x.isOddInteger, x.isCanonical][kind].call(x),
      () => native.test(nat(a), kind),
    ]);
    checks.push([
      `mul.test${kind}`,
      () => [x.isInteger, x.isNegative, x.isPositive, x.isEvenInteger, x.isOddInteger, x.isCanonical][kind].call(x.mul(y)),
      () => native.test(pm(), kind),
    ]);
  }
  checks.push([
    "getBits",
    () => x.getBits().join(),
    () => {
      const b = nat(a);
      const w = (sh) => Number(BigInt.asIntN(32, b >> sh));
      return [w(0n), w(32n), w(64n), Number(BigInt.asIntN(32, (((b >> 96n) & 0xffn) << 16n) | (((b >> 104n) & 1n) << 31n)))].join();
    },
  ]);
  checks.push(["toInt64", () => x.toInt64(), () => native.toInteger(nat(a), 64, true)]);
  checks.push(["toInt32", () => x.toInt32(), () => Number(native.toInteger(nat(a), 32, true))]);
  checks.push(["hashKey", () => x.hashKey() === new NetDecimal(x.toString()).hashKey(), () => true]);
  checks.push([
    "fromBigint",
    () => new NetDecimal(BigInt(Math.trunc(Number(a.split(".")[0])))).toString(),
    () => show(nat(String(BigInt(Math.trunc(Number(a.split(".")[0])))))),
  ]);
  const text = [
    a,
    ` ${a}`,
    `${a} `,
    `+${a}`,
    `${a}e3`,
    `${a}E-2`,
    `${a}e0`,
    `000${a}`,
    `${a}.`,
    `.${a.replace(/^-/, "").replace(".", "")}`,
    `${a},5`,
    "-",
    "",
    "+",
    "1e",
    "0x1",
    "1_0",
    "١٢٣",
    "−5",
    "1.2.3",
    `${a}0000000000`,
    `${a}\n`,
    `\t${a}`,
    "1 2",
    "--1",
    "1e+",
    "e5",
    ".",
    "-.5",
    "5.",
  ][ri(30)];
  checks.push(["parse", () => new NetDecimal(text).bits, () => native.parse(text)]);
  checks.push(["parse.str", () => new NetDecimal(text).toString(), () => show(native.parse(text))]);
  for (const [name, f, g] of checks) {
    const r = errName(f),
      e = errName(g);
    if (r !== e) {
      if (bad++ < 15) console.log("DIFF", name, a, b, dp, modes[mi], "ts:", r, "native:", e);
    }
  }
}
console.log("cases", N, "differences", bad);
