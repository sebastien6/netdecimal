# How the languages are measured against each other

One protocol, three harnesses: `benchmarks/workload.py` (Python), `node/bench/perf.mjs` (TypeScript) and `PerfOracle` in the
[netdecimal-bench](https://github.com/sebastien6/netdecimal-bench) repository (C#). The operations are `add`, `mul`, `div` and `round2`
(`Math.Round(x * y, 2)`, half to even), one per pair of operands.

| | Rule |
|---|---|
| Operands | `benchmarks/operands.txt`: 1,000 pairs `x|y` (seed 7, `benchmarks/operands.py` writes it). Every harness reads the same file: business-like numbers, up to 8 integer digits, scale 0 to 6, never zero. Python parses them to `Decimal`, `NetDecimalPy` or `NetDecimal` before timing, so the figures leave the parsing out. |
| Loop | `for i in 0..n: result[i] = x[i] op y[i]`, into an array that exists before the timing starts, in every language. No `zip`, no list comprehension, no `map`, so Python's iteration helpers are not in the figure. |
| Loop cost | `result[i] = x[i]` is measured with the same protocol and **subtracted**: the figures are the operation (the call, the arithmetic, the object it returns), not the loop that feeds it. The loop's own cost is written next to them (`loop`): about 9 ns per item in Python, 0.6 ns in TypeScript and C#. |
| Warm-up | 1.5 s of passes, by time and not by count: the .NET runtime tiers hot code up after about 100 ms and V8 compiles after a few thousand calls, and the CPU clock needs a moment too. |
| Measure | 5 trials of 60 passes over all the operands, **the median trial**, in ns per operation. |
| Collector | Python: `gc.collect()` before each trial, collector stopped while it runs. TypeScript: `global.gc()` before each trial (run `node --expose-gc`). C#: default (it allocates nothing: `decimal` is a value type). |
| Runs | Each tool repeats the whole run (`--repeat`, 5 for the published charts) and keeps **the best run**: on a laptop one run can vary 2 to 3 times with the scheduler and the JIT (see `runs` in `perf/dotnet.json`). The best run is the steady state a runtime can reach, the same rule for every language. |
| Machine | One machine, quiet, plugged in; the stamp of every chart says which. A WSL2 laptop is a lab, not a server: compare the languages with each other, not with another machine's chart. |

## What is not equal, and why that is fair

- **A result is an object in Python and TypeScript and a value in C#.** Making that object is part of what using a decimal costs there, so it stays
  in the figure. The subtracted loop does not include it.
- **A TypeScript value crosses to Rust as a `bigint`** (`node/README.md`), a Python one is a Rust object held directly. A call through the Node
  API costs about 100 ns whatever the operation (two `bigint` in, one out; measured with an empty function it is 50 ns for the two in and 50 ns for
  the one out). So the TypeScript package does not make that call when it does not have to: a value with a magnitude below 2**53 (nearly every
  price, quantity and rate) is held as a number, a scale and a sign, and `add`, `sub`, `mul` (a product of up to 106 bits is kept as its two factors
  and worked out when `round`, `toString` or anything else asks), `div` (the quotient is kept as two 15-digit halves), `compareTo`, `round`, `truncate`, `floor`, `ceiling`, `neg`, `abs` and `toString` run
  in TypeScript. Every one of those paths is checked against the Rust answer (`node/test/fast_path.test.ts`: 30 and more checks on 60,000 operand pairs, and
  1,000,000 pairs with `node node/bench/fuzz_fast_path.mjs`). `rem`, a `div` whose divisor is 2**52 or more and the values of 2**53 or more still cross. Measured here: add 22, mul 29, div 87, round2 84 ns in TypeScript; 35, 33, 81, 68 in Python (`div` and `round2` are a little slower in TypeScript: the result is a JavaScript object that is allocated, and a mixed run of small values and pending products mispredicts branches).
- **`Decimal` (the C module of Python)** rounds with `round(x * y, 2)`, a function; `NetDecimal` with `(x * y).round(2)`, a method. Both are half to even.
- **Sum, batches and text** (`total`, `dumps`, `loads`) have their own benchmarks (`python/benchmarks/bench_wire.py`, `node/bench/netdecimal.bench.ts`) that read
  the same operands file for the numbers; their figures are compared inside one language, not across.

## Reference figures for .NET

`DOTNET_NS` in `benchmarks/plot.py` and `python/benchmarks/bench_python.py` are .NET 11 on the same laptop with this protocol and this operands file
(`python bench/perf_matrix.py --only 11` of netdecimal-bench). They used to be 9, 14, 81 and 14 ns, measured with other operands and a different loop. Now: add 5, mul 4, div 22, round2 14 ns (best of 3 runs).
