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
  for (const [name, f, g] of checks) {
    const r = errName(f),
      e = errName(g);
    if (r !== e) {
      if (bad++ < 15) console.log("DIFF", name, a, b, dp, modes[mi], "ts:", r, "native:", e);
    }
  }
}
console.log("cases", N, "differences", bad);
