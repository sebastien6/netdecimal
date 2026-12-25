// ns per operation of the TypeScript package, with the protocol of benchmarks/workload.py (read benchmarks/METHOD.md): the same operands file,
// the same loop into an array made beforehand, the loop's own cost subtracted, a 1.5 s warm-up (V8 tiers hot code up after a while), then
// 5 trials of 60 passes, the median. It takes no argument and reads no environment: the operands are benchmarks/operands.txt and the package is
// the built node/dist, nothing a caller could point elsewhere. Run `node --expose-gc node/bench/perf.mjs` after `pnpm build` (the garbage collector runs before each trial).
//   node --expose-gc node/bench/perf.mjs   -> one line of JSON: {"add":..,"mul":..,"div":..,"round2":..,"loop":..}
import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const dist = resolve(here, "../dist/index.js");
const { NetDecimal } = await import(pathToFileURL(dist).href);
const pairs = readFileSync(resolve(here, "../../benchmarks/operands.txt"), "utf8")
  .trim()
  .split("\n")
  .map((l) => l.split("|"));
const xs = pairs.map(([x]) => new NetDecimal(x));
const ys = pairs.map(([, y]) => new NetDecimal(y));
const n = xs.length;
const out = new Array(n).fill(null);
const WARMUP_MS = 1500;
const TRIALS = 5;
const PASSES = 60;

const loops = {
  loop: () => {
    for (let i = 0; i < n; i++) out[i] = xs[i];
  },
  add: () => {
    for (let i = 0; i < n; i++) out[i] = xs[i].add(ys[i]);
  },
  mul: () => {
    for (let i = 0; i < n; i++) out[i] = xs[i].mul(ys[i]);
  },
  div: () => {
    for (let i = 0; i < n; i++) out[i] = xs[i].div(ys[i]);
  },
  round2: () => {
    for (let i = 0; i < n; i++) out[i] = xs[i].mul(ys[i]).round(2);
  },
};

function medianNs(run) {
  for (const start = performance.now(); performance.now() - start < WARMUP_MS; ) run();
  const trials = [];
  for (let t = 0; t < TRIALS; t++) {
    globalThis.gc?.();
    const s = process.hrtime.bigint();
    for (let k = 0; k < PASSES; k++) run();
    trials.push(Number(process.hrtime.bigint() - s) / (n * PASSES));
  }
  return trials.sort((a, b) => a - b)[TRIALS >> 1];
}

const loop = medianNs(loops.loop);
const res = {};
for (const op of ["add", "mul", "div", "round2"]) res[op] = Math.max(medianNs(loops[op]) - loop, 0);
res.loop = loop;
console.log(JSON.stringify(res));
