# netdecimal for Node

The arithmetic of .NET `System.Decimal` and the JSON text of Newtonsoft.Json, for TypeScript and JavaScript. The work is done in
Rust ([`netdecimal-core`](https://crates.io/crates/netdecimal-core)). Node 22.12 or later, ESM (CommonJS can `require()` it).

```bash
npm install netdecimal
```

[API documentation](https://sebastien6.github.io/netdecimal/typescript/index.html)

```ts
import { NetDecimal, MidpointRounding, total } from "netdecimal";
import { dumps, loads } from "netdecimal/wire";

new NetDecimal("1.50").mul(2).toString();                              // "3.00"
new NetDecimal(1).div(3).toString();                                   // "0.3333333333333333333333333333"
new NetDecimal("1234.5678").toString("N2", { culture: "de-DE" });      // "1.234,57" (ToString(format, culture); C E F G N P R and custom formats)
new NetDecimal("2.5").round(0, MidpointRounding.AwayFromZero);         // 3
NetDecimal.fromDouble(0.1, { dotnet: 11 });                            // the (decimal)double cast of a given .NET version
total(["0.1", "0.2", "0.3"]);                                          // 0.6, in one native call

dumps({ price: new NetDecimal("1.50"), units: new NetDecimal(100) });  // {"price":1.50,"units":100.0}
loads('{"price":1.50}');                                               // { price: NetDecimal('1.50') }, never a float
```

## Coming from .NET: what to watch

- **No operators.** Use `add`, `sub`, `mul`, `div`, `rem`, `lt`, `equals`... `a + b` and `a < b` throw a `TypeError`.
- **Never let a decimal pass through a `number`.** Build from text or `bigint`; a fraction such as `0.1` is refused. Read JSON
  with `loads`, not `JSON.parse`. `JSON.stringify` writes a `NetDecimal` as a string.
- **`1.0` and `1` are the same value in JavaScript.** `dumps` writes a safe integer as a .NET `int`; write a whole `double` with
  `new Double(1)` (`1.0`), and a whole `decimal` as `new NetDecimal(1)`.
- **Dates.** `NetDateTime` keeps 7 fraction digits and the zone (`Z`: `DateTime` UTC; minutes: `DateTimeOffset`); `Date` is
  written as UTC with milliseconds; `NetDate` is a date alone. `loads` leaves dates as strings.
- **Key order.** Plain objects list keys such as `"2"` and `"10"` first. Use a `Map` (and `loads(x, { objects: "map" })`).
- **Fail closed.** `undefined`, class instances, `Set`... throw a `TypeError` (spread a DTO: `{ ...dto }`).
- **.NET Core 3.0 and 3.1** write some large doubles (between 1e16 and 1e25) with 16 or 17 digits; `dumps(tree, { dotnet: 3 })` does the same, any other `dotnet` writes what .NET 5 and later write.
- **.NET Framework** formats a `double` differently from .NET Core 3.0 and later, which is what `dumps` imitates.

## API beside the Python package

| Python | TypeScript |
|---|---|
| `a + b`, `a / b`, `-a`, `abs(a)` | `a.add(b)`, `a.div(b)`, `a.neg()`, `a.abs()` |
| `a == b`, `a < b`, `hash(a)` | `a.equals(b)`, `a.lt(b)`, `a.compareTo(b)`, `a.hashKey()` |
| `OverflowError`, `ZeroDivisionError`, `ValueError` | `OverflowError`, `DivideByZeroError`, `FormatError` / `RangeError` |
| `NetDecimal.from_double(x, dotnet=10)` | `NetDecimal.fromDouble(x, { dotnet: 10 })` |
| `NetDecimal.from_single(x, dotnet=10)` | `NetDecimal.fromSingle(x, { dotnet: 10 })` |
| `to_decimal()`, the pure-Python fallback | none: the native module is required |
| `wire.unknown_type_count()`, `shadow()` | `unknownTypeCount()`, `shadow()` |

## How close to .NET

Measured against .NET 8 and Newtonsoft.Json 13 with [netdecimal-bench](https://github.com/sebastien6/netdecimal-bench) (see the chart in the repository, `benchmarks/results/parity.png`):
5,000,000 arithmetic operations (56 differ, all `%` of extreme operands, where this library is mathematically exact and .NET 8 is
not), 5,000,000 `(decimal)double` casts and 1,000,000 JSON documents (no difference). The tests replay 114,543 operations,
1,000,000 casts (both modes) and 8,300 documents recorded from .NET. The exact cast (.NET 11 and later) was recorded on .NET 11; the 15-digit cast was checked on .NET 3.1 to 10.

## Speed

Measured with [netdecimal-bench](https://github.com/sebastien6/netdecimal-bench) on a WSL2 laptop, Node 24: an operation is about 0.15 to 0.4 microseconds. For 10,000 rows of 11 fields, `dumps` takes
about 18 ms and `loads` 26 ms (`JSON.stringify` 3 ms and `JSON.parse` 4 ms, which lose decimals and do not write .NET text): the
cost is one crossing between JavaScript and Rust per field.

## Platforms

Linux x64 and arm64 (glibc 2.17 or later, and musl), Windows x64 and arm64.

## Develop

```bash
pnpm install
pnpm build        # native module (needs Rust), then the minified bundle and the declarations
pnpm typecheck && pnpm coverage
```
