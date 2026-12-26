// The values below 2**53 are added, multiplied, compared, rounded and written in TypeScript, without the native module. These tests compare every one
// of those paths with the native (Rust) answer on seeded random operands that sit around the limits of the fast paths.
import { expect, test } from "vitest";
import * as native from "../native/index.js";
import { MidpointRounding, NetDecimal } from "../ts/index.ts";

let seed = 20261226;
const rnd = (): number => {
  seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
  return seed / 4294967296;
};
const ri = (n: number): number => Math.floor(rnd() * n);
const EDGES = [0n, 1n, 2n, 9n, 10n, 99n, 2n ** 26n, 2n ** 32n, 2n ** 52n, 2n ** 53n - 1n, 2n ** 53n, 2n ** 53n + 1n, 10n ** 15n, 10n ** 16n, 2n ** 96n - 1n];
const SCALES = [0, 0, 1, 2, 2, 3, 6, 10, 15, 16, 20, 28];

function operand(): string {
  const k = rnd();
  let m: bigint;
  if (k < 0.25) m = EDGES[ri(EDGES.length)]! + BigInt(ri(3) - 1) * (rnd() < 0.3 ? 1n : 0n);
  else if (k < 0.45) m = BigInt(ri(1_000_000));
  else m = BigInt(Math.floor(rnd() * 2 ** (20 + ri(34)))) * (rnd() < 0.2 ? BigInt(Math.floor(rnd() * 2 ** ri(40))) : 1n);
  m = m < 0n ? 0n : m >= 2n ** 96n ? 2n ** 96n - 1n : m;
  const s = rnd() < 0.8 ? SCALES[ri(SCALES.length)]! : ri(29);
  let digits = m.toString();
  if (s > 0) {
    digits = digits.padStart(s + 1, "0");
    digits = `${digits.slice(0, -s)}.${digits.slice(-s)}`;
  }
  return (rnd() < 0.4 && m !== 0n ? "-" : "") + digits;
}

const show = (bits: bigint): string => native.format(bits);
const modes = [
  MidpointRounding.ToEven,
  MidpointRounding.AwayFromZero,
  MidpointRounding.ToZero,
  MidpointRounding.ToNegativeInfinity,
  MidpointRounding.ToPositiveInfinity,
];

function same(name: string, ts: () => unknown, rust: () => unknown, context: string): string | null {
  const run = (f: () => unknown): string => {
    try {
      return String(f());
    } catch {
      return "ERR";
    }
  };
  const got = run(ts);
  const want = run(rust);
  return got === want ? null : `${name} ${context}: ts ${got}, native ${want}`;
}

test("the TypeScript fast paths give the native answers (60,000 random operand pairs, 25 checks each)", () => {
  const wrong: string[] = [];
  for (let i = 0; i < 60_000; i++) {
    const a = operand();
    const b = operand();
    const x = new NetDecimal(a);
    const y = new NetDecimal(b);
    const na = native.parse(a);
    const nb = native.parse(b);
    const product = (): bigint => native.mul(na, nb);
    const dp = ri(29);
    const mode = ri(5);
    const context = `${a} | ${b} | ${dp} ${modes[mode]}`;
    const checks = [
      same(
        "add",
        () => x.add(y),
        () => show(native.add(na, nb)),
        context,
      ),
      same(
        "sub",
        () => x.sub(y),
        () => show(native.sub(na, nb)),
        context,
      ),
      same(
        "mul",
        () => x.mul(y),
        () => show(product()),
        context,
      ),
      same(
        "compare",
        () => x.compareTo(y),
        () => native.compare(na, nb),
        context,
      ),
      same(
        "equals",
        () => x.equals(y),
        () => native.compare(na, nb) === 0,
        context,
      ),
      same(
        "neg",
        () => x.neg(),
        () => show(native.negate(na)),
        context,
      ),
      same(
        "abs",
        () => x.abs(),
        () => show(native.compare(na, native.parse("0")) < 0 ? native.negate(na) : na),
        context,
      ),
      same(
        "sign",
        () => x.sign(),
        () => native.sign(na),
        context,
      ),
      same(
        "toString",
        () => x.toString(),
        () => show(na),
        context,
      ),
      same(
        "bits",
        () => x.bits,
        () => na,
        context,
      ),
      same(
        "scale",
        () => x.scale,
        () => Number((na >> 96n) & 0xffn),
        context,
      ),
      same(
        "isNegative",
        () => x.isNegative(),
        () => native.test(na, 1),
        context,
      ),
      same(
        "truncate",
        () => x.truncate(),
        () => show(native.integral(na, 0)),
        context,
      ),
      same(
        "floor",
        () => x.floor(),
        () => show(native.integral(na, 1)),
        context,
      ),
      same(
        "ceiling",
        () => x.ceiling(),
        () => show(native.integral(na, 2)),
        context,
      ),
      same(
        "round",
        () => x.round(dp, modes[mode]),
        () => show(native.round(na, dp, mode)),
        context,
      ),
      // a product is kept as its two factors until something needs it: every way of asking
      same(
        "mul.round",
        () => x.mul(y).round(dp, modes[mode]),
        () => show(native.round(product(), dp, mode)),
        context,
      ),
      same(
        "mul.round(2)",
        () => x.mul(y).round(2),
        () => show(native.round(product(), 2, 0)),
        context,
      ),
      same(
        "mul.toString",
        () => x.mul(y).toString(),
        () => show(product()),
        context,
      ),
      same(
        "mul.scale",
        () => x.mul(y).scale,
        () => Number((product() >> 96n) & 0xffn),
        context,
      ),
      same(
        "mul.sign",
        () => `${x.mul(y).sign()}${x.mul(y).isNegative()}${x.mul(y).isZero()}`,
        () => `${native.sign(product())}${native.test(product(), 1)}${native.sign(product()) === 0}`,
        context,
      ),
      same(
        "mul.add",
        () => x.mul(y).add(y),
        () => show(native.add(product(), nb)),
        context,
      ),
      same(
        "mul.compare",
        () => x.mul(y).compareTo(x),
        () => native.compare(product(), na),
        context,
      ),
      same(
        "mul.neg",
        () => x.mul(y).neg(),
        () => show(native.negate(product())),
        context,
      ),
      same(
        "new(mul)",
        () => new NetDecimal(x.mul(y)),
        () => show(product()),
        context,
      ),
    ];
    for (const c of checks) if (c !== null && wrong.length < 10) wrong.push(c);
  }
  expect(wrong).toEqual([]);
});

test("a zero keeps its scale and never its sign", () => {
  expect(new NetDecimal("-0.00").toString()).toBe("0.00");
  expect(new NetDecimal("-0.00").isNegative()).toBe(false);
  expect(new NetDecimal("0.5").sub("0.5").toString()).toBe("0.0");
  expect(new NetDecimal("-0.5").add("0.5").toString()).toBe("0.0");
  expect(new NetDecimal("0.10").mul("0").toString()).toBe("0.00"); // .NET: the natural scale of a zero product of small operands
  expect(new NetDecimal("0.00").neg().toString()).toBe("0.00");
});

test("the 15-digit limit of the text fast path", () => {
  expect(new NetDecimal("123456789012345").toString()).toBe("123456789012345");
  expect(new NetDecimal("1234567890123456").toString()).toBe("1234567890123456");
  expect(new NetDecimal("12345678901234567890.123456789012345").bits).toBe(native.parse("12345678901234567890.123456789012345"));
  expect(new NetDecimal("0.000000000000001").bits).toBe(native.parse("0.000000000000001"));
  expect(new NetDecimal("+1.5").toString()).toBe("1.5");
  expect(new NetDecimal(" 1.5 ").toString()).toBe("1.5");
});

test("min, max, clamp, the predicates and the text the constructor reads give the native answers (30,000 random cases)", () => {
  const wrong: string[] = [];
  const picks = [NetDecimal.min, NetDecimal.max, NetDecimal.minMagnitude, NetDecimal.maxMagnitude];
  const texts = (a: string): string[] => [
    a,
    ` ${a}`,
    `${a} `,
    `+${a}`,
    `${a}e3`,
    `${a}E-2`,
    `000${a}`,
    `${a}.`,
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
    `${a}\n`,
    "--1",
    "e5",
    ".",
    "-.5",
    "5.",
  ];
  for (let i = 0; i < 30_000; i++) {
    const a = operand();
    const b = operand();
    const c = operand();
    const x = new NetDecimal(a);
    const y = new NetDecimal(b);
    const z = new NetDecimal(c);
    const [na, nb, nc] = [native.parse(a), native.parse(b), native.parse(c)];
    const context = `${a} | ${b} | ${c}`;
    const checks = [
      ...picks.map((f, k) =>
        same(
          `pick${k}`,
          () => f(x, y),
          () => show(native.pick(k, na, nb)),
          context,
        ),
      ),
      same(
        "copySign",
        () => x.copySign(y),
        () => show(native.pick(4, na, nb)),
        context,
      ),
      same(
        "clamp",
        () => x.clamp(y, z),
        () => show(native.clamp(na, nb, nc)),
        context,
      ),
      same(
        "clamp(mul)",
        () => x.mul(y).clamp(y, z),
        () => show(native.clamp(native.mul(na, nb), nb, nc)),
        context,
      ),
      ...[0, 1, 2, 3, 4, 5].map((kind) => {
        const test = [x.isInteger, x.isNegative, x.isPositive, x.isEvenInteger, x.isOddInteger, x.isCanonical][kind]!;
        return same(
          `predicate${kind}`,
          () => test.call(x.mul(y)),
          () => native.test(native.mul(na, nb), kind),
          context,
        );
      }),
      same(
        "getBits",
        () => x.getBits().join(),
        () => {
          const word = (shift: bigint): number => Number(BigInt.asIntN(32, na >> shift));
          const flags = (((na >> 96n) & 0xffn) << 16n) | (((na >> 104n) & 1n) << 31n);
          return [word(0n), word(32n), word(64n), Number(BigInt.asIntN(32, flags))].join();
        },
        context,
      ),
      ...texts(a).map((t) =>
        same(
          `text ${JSON.stringify(t)}`,
          () => new NetDecimal(t).bits,
          () => native.parse(t),
          context,
        ),
      ),
    ];
    for (const r of checks) if (r !== null && wrong.length < 10) wrong.push(r);
  }
  expect(wrong).toEqual([]);
});
