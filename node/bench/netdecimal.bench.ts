// Run with `pnpm bench` (after `pnpm build`): the built, minified package, as an application uses it.
import { test } from "vitest";
import { MidpointRounding, NetDecimal, total } from "../dist/index.js";
import { dumps, loads } from "../dist/wire.js";

// Business-like operands: up to 8 integer digits, scale 0 to 6 (the same shape as the Python benchmark).
let seed = 7;
const random = (n: number) => {
  seed = (seed * 48271) % 2147483647;
  return seed % n;
};
const operand = () => {
  const scale = random(7);
  return `${1 + random(10 ** (1 + random(8)) - 1)}${scale ? `.${String(random(10 ** scale)).padStart(scale, "0")}` : ""}`;
};
const texts = Array.from({ length: 1000 }, operand);
const xs = texts.map((t) => new NetDecimal(t));
const ys = Array.from({ length: 1000 }, () => new NetDecimal(operand()));
const numbers = texts.map(Number);

test("1,000 operations", async ({ bench }) => {
  await bench.compare(
    bench("parse", () => void texts.map((t) => new NetDecimal(t))),
    bench("add", () => void xs.map((x, i) => x.add(ys[i]!))),
    bench("mul", () => void xs.map((x, i) => x.mul(ys[i]!))),
    bench("div", () => void xs.map((x, i) => x.div(ys[i]!))),
    bench("mul then round 2", () => void xs.map((x, i) => x.mul(ys[i]!).round(2, MidpointRounding.ToEven))),
    bench("toString", () => void xs.map(String)),
    bench("min", () => void xs.map((x, i) => NetDecimal.min(x, ys[i]!))),
    bench("isInteger", () => void xs.map((x) => x.isInteger())),
    bench("toInt64", () => void xs.map((x) => x.toInt64())),
    bench("getBits", () => void xs.map((x) => x.getBits())),
    bench("tryParse", () => void xs.map(() => NetDecimal.tryParse(" 1,234,567.89- "))),
  );
});

test("sum of 1,000 values", async ({ bench }) => {
  await bench.compare(
    bench("number (not exact)", () => void numbers.reduce((a, b) => a + b, 0)),
    bench("NetDecimal, item by item", () => void xs.reduce((a, b) => a.add(b), new NetDecimal(0))),
    bench("total (one call)", () => void total(xs)),
  );
});

const rows = Array.from({ length: 10_000 }, (_, i) => ({
  Id: i,
  Code: `EX${String(i).padStart(6, "0")}`,
  Name: `Centre operationnel numero ${i}`,
  Parent: i % 7,
  Updated: "2026-12-01T10:00:00",
  Active: true,
  Note: null,
  Weight: 12.5,
  Label: `C${i}`,
  Group: Math.floor(i / 3),
}));
const exact = rows.map((r, i) => ({ ...r, Amount: new NetDecimal(`${i}.50`) }));
const payload = dumps(exact);

test("10,000 rows of JSON", async ({ bench }) => {
  await bench.compare(
    bench("wire.dumps (with NetDecimal)", () => void dumps(exact)),
    bench("wire.dumps (no decimal)", () => void dumps(rows)),
    bench("JSON.stringify (no decimal, not .NET text)", () => void JSON.stringify(rows)),
    bench("wire.loads (exact decimals)", () => void loads(payload)),
    bench("JSON.parse (floats, not exact)", () => void JSON.parse(payload.toString())),
  );
});
