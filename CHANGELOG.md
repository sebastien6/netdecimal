# Changelog

All notable changes are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/) and the project follows [semantic versioning](https://semver.org/).

## [Unreleased]

### Added

- **`loads(data, style="stj")` in Python and `loads(data, { style: "stj" })` in TypeScript, and `netdecimal_core::json::parse_stj`**: the JSON that `Utf8JsonReader` / `JsonDocument` accept with
  their default options. The syntax is the strict one already in use (no comments, no trailing comma, no `NaN`); the differences from `loads` are a byte order mark that is refused, at most
  64 levels of nesting (the 65th container is refused even when empty), and a decimal rounded the way `GetDecimal` rounds it: when 29 digits fit and more follow the first dropped digit
  decides (half up), when the 29th does not fit or the scale is above 28 a tie goes to the even digit (`decimal.Parse` rounds every tie to even). A lone surrogate escape and bytes that are not UTF-8 are
  refused (`GetString` throws for them). Checked against real .NET Core 3.1, 5, 6, 7, 8, 9, 10 and 11 on 11,554,962 cases of the reader oracle of netdecimal-bench (9,024,324 compared, the rest
  read comments or trailing commas, which the core reader refuses): 0 differences on every runtime (`cargo run --release --example stj_read_replay`), and 57,994 recorded answers
  (`testdata/dotnet/read-stj-dotnet.tsv.gz`) replayed by the tests of the core, of Python and of TypeScript. With `numbers="float"` the double is the correctly rounded one: .NET Core 3.1 to 6 are one
  unit in the last place away for some 16 to 17 digit numbers, and every .NET up to 11 for `-9777243666452067328.0`. Not imitated: comments, trailing commas, a depth other than 64.
- **`dumps(tree, style="stj", numbers_as_strings=False)` in Python and `dumps(tree, { style: "stj", numbersAsStrings })` in TypeScript**: the JSON `System.Text.Json` writes (default
  encoder, `JsonNumberHandling.WriteAsString`), through the core writer below. A value .NET refuses (NaN, an infinity, an integer beyond 64 bits, 64 levels of nesting) raises
  `ValueError` (Python) or `RangeError` (TypeScript). `shadow` takes the same arguments. Additions only: the default style is still Newtonsoft and nothing else changes. Both
  packages replay the 187,865 recorded .NET 8 answers (the rows a language cannot express are skipped: 32-bit floats, 100 ns ticks in Python, `DateTimeOffset` at offset 0).
- **`netdecimal_core::json::Writer::stj`: the JSON that `System.Text.Json` writes**, next to the Newtonsoft style (`StjOptions`: `date_only`, `core3`, `numbers_as_strings` for `JsonNumberHandling.WriteAsString`).
  The default encoder (every non-ASCII character and `& ' + < > \``, `"` as `\uXXXX`), a whole double without `.0`, a decimal with its scale and no added `.0`, `-0`, floats
  (`Writer::single`), NaN and the infinities refused (or `"NaN"` with `numbers_as_strings`), integers beyond 64 bits refused, and the 64 level depth limit are reported as a `WriteError`
  (`Writer::error`, `Writer::finish`). Not imitated yet: the relaxed encoder (its table of safe characters follows the Unicode version of each runtime), indentation, a float on .NET
  Core 3.x.
  Checked against real .NET: 187,865 recorded answers (`testdata/dotnet/wire-stj-dotnet.tsv.gz`, replayed by `cargo test`), and all 32,095,329 expressible cases of a 59,268,630 case
  run of [netdecimal-bench](https://github.com/sebastien6/netdecimal-bench) (`cargo run --release --example stj_replay`) on each of .NET Core 3.1, 5, 6, 7, 8, 9, 10 and 11: no difference on
  8, 7, 10, 11, 5 (and 3.1 with `core3`); two documented exceptions, 112 `DateOnly` cases on .NET 6 (no converter before .NET 7) and 4 doubles on .NET 9 (written with 16 digits where the
  other runtimes write 17).

### Changed

- **The JSON wire code now lives in `netdecimal-core`** (feature `json`, module `netdecimal_core::json`): one `Writer` (every byte of `dumps`: commas, escaping, doubles, dates,
  decimals with their scale) and one `parse` with a `Visitor` (the scanner of `loads`). The Python and Node bindings only walk their own objects and build their own values;
  before, the formatting file was shared by a `#[path]` include and the reader was written twice. No change of behavior and no change of API. Checked old build against new on
  700,000 `loads` documents (valid, almost valid and broken, in both packages, every option), 100,000 `dumps` trees (both packages, every option) and about 200 hand-picked cases
  per package: same bytes, same values, same errors; the 1,000,000-document parity suite against .NET 8 is still identical; Python and TypeScript test suites and the tests of the
  released v1.4.0 pass; `dumps` and `loads` are not slower (Python `loads` about 10% faster).

- **Everything that runs real .NET moved to [netdecimal-bench](https://github.com/sebastien6/netdecimal-bench):** the C# oracles and generators (`tools/live_oracle`, `tools/wire_oracle`,
  `tools/members`), the parity runs, the speed benchmarks against .NET and against other libraries, and their charts. This repository holds no C# any more; `testdata/dotnet/` (the
  recorded answers that the tests replay without .NET) stays, and so do the criterion benchmarks of the Rust core and the fuzz targets. The `bench` workflow runs only the criterion
  benchmarks. `pnpm bench` and the vitest benchmark file are gone (the bench repository measures the TypeScript package). The parity chart keeps its address until the next release.

## [1.4.0] - 2026-12-26

### Changed

- **TypeScript is 3 to 5 times faster on the usual values** (`node/ts/index.ts`; no change of result, no change of API). A call into the Rust module costs about 100 ns
  (a decimal crosses as a `bigint`), more than the arithmetic. A value with a magnitude below 2**53 is now held as a number, a scale and a sign, and `add`,
  `sub`, `mul`, `compareTo`, `equals`, `round`, `truncate`, `floor`, `ceiling`, `neg`, `abs`, `sign`, `scale` and `toString` run in TypeScript without a native call; a
  product of up to 106 bits is kept as its two factors and worked out exactly (two-product arithmetic on doubles) when it is rounded or read. Text of up to 15 digits is
  read in TypeScript too. `div` of two values below 2**53 runs in TypeScript as well (the quotient is built as two 15-digit halves with exact double arithmetic, rounded half
  to even and stripped of trailing zeros as the Rust division does; it is only turned into a `bigint` if something asks for it), and so does `round` of a product whose result is
  wider than 53 bits. Protocol of `benchmarks/METHOD.md` on the same laptop: add 125 to 22 ns, mul 117 to 29, div 178 to 87, round2 245 to 84. Python on that machine: 35, 33, 81, 68.
  Checked against the Rust answer on 4,600,000 random operand pairs (up to 40 checks each, magnitudes around 2**26, 2**32, 2**53 and 2**96, every scale, zeros, negatives), against
  2,000,000 operations on .NET 8 (1,000,000 stress and 1,000,000 prices and rates; only the known `%` cases differ), 400,000 on .NET 3.1, 6 and 11 and by
  `node/test/fast_path.test.ts`; 0 differences.
- **One benchmark protocol for Python, TypeScript and C#** (`benchmarks/METHOD.md`). Before, each harness had its own operands (seeds 7 and 42, a third generator in the Node
  benchmark), TypeScript got one warm-up pass where .NET got 1.5 s, Python timed a `zip` comprehension, and the .NET reference figures were typed in. Now every language
  reads `benchmarks/operands.txt`, runs the same indexed loop into an array made beforehand, warms up for 1.5 s, takes the median of 5 trials and subtracts the cost of
  the loop itself (`benchmarks/workload.py`, `node/bench/perf.mjs`, `PerfOracle` in netdecimal-bench). `DOTNET_NS` was remeasured on .NET 11 (add 5, mul 4, div 22,
  round2 14 ns; it was 9, 14, 81, 14). The same machine gives Python `NetDecimal` 34 ns for `add` and TypeScript 125 ns.
- The charts (`make plot`, `make parity`, the accuracy chart) are drawn with plotly instead of matplotlib, through one module (`tools/charts.py`: the helix theme and a writer that saves an interactive HTML page and the PNG together). Pillow, which matplotlib needs, leaves the lock file with it. The PNG export needs a Chrome or Chromium.
- `to_single(dotnet=11)` / `toSingle({ dotnet: 11 })` / `Decimal::to_f32_exact` now rounds once, as .NET 11 does: the float32 nearest to the decimal. It narrowed the
  nearest double before, which rounds twice and missed 39 of 3,300,000 conversions on .NET 11 (`-16777217.0000000009`, `16777217.0000000001`). Checked against
  .NET 11: 0 differences left (negative zero apart). Up to .NET 10 nothing changes (`to_double` narrowed, two roundings, as the runtime does).
- CI builds and tests the Python package on the oldest and the newest supported versions (3.11 and 3.15), and reports on the 3.16 prerelease (it cannot fail the build). 3.15 is now a trove classifier.

### Added

- **Rust standard traits for `Decimal`** (crate `netdecimal-core`; Python and TypeScript are untouched): `PartialOrd` (`<`, `>`, `<=`, `>=`; the same number at two
  scales is ordered by scale, so the order agrees with `==`; `Decimal::compare` stays the .NET `CompareTo`), `Default`, the operators `+ - * / %` and
  their `*Assign` forms (by value and by reference; a result that does not fit or a division by zero **panics**, as integers do, and `try_add` and friends
  still return the error), `Sum` and `Product` (`Decimal::try_sum` and `try_product` return the error), and `num_traits::Zero` and `One`. There is no `Ord`: its by-value
  `min`, `max` and `clamp` would hide the methods of `Decimal` of the same names and break callers. New optional feature **`serde`**: a `Decimal` is written as a
  string with its scale (`"1.50"`, so no reader turns it into a double) and read from a string or an integer; a JSON float is refused.
- **All five rounding modes of `Math.Round`** (`MidpointRounding.ToZero`, `ToNegativeInfinity`, `ToPositiveInfinity` next to `ToEven` and `AwayFromZero`): Rust `MidpointRounding` (a `#[non_exhaustive]` enum, so this adds variants), Python `MidpointRounding.TO_ZERO`, `TO_NEGATIVE_INFINITY`, `TO_POSITIVE_INFINITY`, TypeScript `MidpointRounding.ToZero`, `ToNegativeInfinity`, `ToPositiveInfinity`. 200,000 roundings per runtime: .NET Core 3.1 and 5 to 11 answer identically, and Rust, both Python backends and TypeScript match them; 40,000 recorded (`testdata/dotnet/round_vectors.txt.gz`).
- **`ToString(format, culture)`** (Rust `Decimal::format`, Python `to_string(format, culture, dotnet=)`, TypeScript `toString(format, { culture, dotnet })`): the standard formats `C`, `E`, `F`, `G`, `N`, `P`, `R` and custom formats, written with the symbols of the nine cultures of the table (which now also holds the currency, number and percent patterns and digits, probed from ICU 74). A port of the formatting of the runtime. 200,000 formats per runtime: 0 differences on .NET Core 3.1 (invariant culture) and on 5 to 11 (every culture), in Rust, both Python backends and TypeScript; `dotnet` selects the two differences found (before 7 `R` is refused for a decimal, before 6 a precision has at most two digits); 30,000 recorded (`testdata/dotnet/format_vectors.txt.gz`); a fuzz target (`fuzz_format`). Known difference: a precision above 1,000,000 digits is refused. `NumberFormat` is now `#[non_exhaustive]`.
- **Benchmark charts on the documentation site**: the `docs` workflow checks out `netdecimal-bench`, copies its interactive plotly pages (and PNGs) to `benchmarks/` on GitHub Pages and links them from the front page (`tools/docs/benchmarks.py`). Nothing is shown until the pages are committed there (`make results` in that repository).
- **`styles` suite in the parity run**: parse with `NumberStyles` and nine cultures, Python and TypeScript against real .NET.
- **`NumberStyles` and cultures for `parse` / `try_parse`** (Rust `Decimal::parse_styles`, Python `NetDecimal.parse` and `try_parse(text, styles, culture, dotnet=)`, TypeScript
  `NetDecimal.parse` and `tryParse(text, { styles, culture, dotnet })`): every style a decimal accepts (parentheses, exponent, currency symbol, trailing sign, thousands...)
  in the invariant culture and in en-US, en-GB, fr-FR, de-DE, es-ES, it-IT, pt-BR and ja-JP, from a fixed table (ICU 74 / CLDR 44; the machine's culture is never read).
  `AllowHexSpecifier` and unknown bits are refused as .NET refuses them. `dotnet=11` makes a space, U+00A0 and U+202F match each other. Checked against real .NET on
  150,000 texts per runtime: 0 differences on 3.1 (invariant culture only) and on 5 to 11 (every culture), in Rust, both Python backends and TypeScript, negative zero
  apart; 30,026 vectors recorded (`testdata/dotnet/parse_styles_vectors.txt.gz`), a fuzz target (`fuzz_parse_styles`). The default of `try_parse` is unchanged.
- **Which .NET version has which member** (`testdata/dotnet/decimal_members_by_version.tsv`, made by `tools/members`): 213 public members of `System.Decimal` and
  `Math`/`Convert` overloads on .NET Core 3.1, 5 to 11. Nothing of 3.1 is removed later; the span forms of `GetBits` came with .NET 5, `Decimal.Min`, `Max`, `Clamp`,
  `Sign`, `CopySign`, `IsInteger` and the other generic-math members with .NET 7 (`Math.Min`, `Max`, `Clamp`, `Sign` exist on every version), UTF-8 `Parse` and `TryFormat`
  with .NET 8, `TryParsePartial` with .NET 11. Checked by `python/tests/test_dotnet_members.py`.
- **`dumps(tree, dotnet=3)`** / `dumps(tree, { dotnet: 3 })`: the doubles of .NET Core 3.0 and 3.1. Newtonsoft.Json there writes a double whose shortest text is exactly
  halfway to the next double with 16 or 17 digits (`6.144396000000001E+20`, where .NET 5 and later write `6.144396E+20`): about 1 in 300 doubles between 1e16 and 1e25.
  Measured on 1,000,000 random doubles and 1,000,000 chosen ones: 0 differences against .NET Core 3.1.32 and .NET 5 to 11, in Python and TypeScript
  (7,560 recorded vectors, `testdata/dotnet/wire_double_core3_vectors.txt.gz`). The default (`dotnet=9`) and every other value write what they wrote before; `shadow` takes `dotnet` too.
- `(decimal)float`, in Rust, Python and TypeScript. Nothing existing changes.
  - `NetDecimal.from_single(x, dotnet=9)` / `NetDecimal.fromSingle(x, { dotnet })` / `Decimal::from_f32` and `from_f32_exact`. A Python float or a JavaScript
    number is first narrowed to 32 bits, as `(float)x` does. Up to .NET 10 (`dotnet` below 11) the float is rounded to **7 significant digits**, half to even
    (`from_single(0.1)` is `0.1`, `from_single(16777216)` is `16777220`); from .NET 11 the cast is exact (`from_single(0.1, dotnet=11)` is
    `0.100000001490116119384765625`). `OverflowError` for NaN, the infinities, a magnitude beyond the float32 range or of 2**96 or more.
  - Checked against 500,000 floats on each of .NET 3.1, 5, 6, 7, 9, 10 and 11: 0 differences in Rust, Python (both backends) and TypeScript. 50,000 recorded
    vectors per mode (`testdata/dotnet/from_single*.txt.gz`) replay in Python and Node; a new libFuzzer target `fuzz_from_f32` covers every bit pattern.
  - The parity run has a new suite `single` (`tools/live_oracle/gen_single.py`).
- `TryParse`, in Rust, Python and TypeScript. Nothing existing changes.
  - `NetDecimal.try_parse(text)` / `NetDecimal.tryParse(text)` / `Decimal::try_parse(text)` is `decimal.TryParse(text, out d)` in the invariant culture
    (`NumberStyles.Number`): it returns the value, or `None` / `null` where .NET returns false (text that is not a number, or a value that does not fit).
    It takes white space (space and U+0009 to U+000D) around the number, one sign before or after it (`"1.5-"` is `-1.5`), a point, and commas
    between the digits (`"1,234.50"`); it refuses an exponent, a currency symbol, parentheses and digits of other scripts. More than 28 decimals
    are rounded half to even, as `decimal.Parse` does. A `TypeError` is raised for anything but a string.
  - The constructor is unchanged and stays more lenient (`NetDecimal("1.5e3")` is `1500`; `try_parse("1.5e3")` is `None`).
  - Checked against 300,000 texts on each of .NET 3.1, 5, 6, 7, 8, 9, 10 and 11 (all eight runtimes give the same answers): 0 differences, apart
    from the known one below. 10,000 recorded vectors (`tests/data/parse_vectors.txt.gz`) replay in Python (both backends) and Node.
  - Known difference: .NET keeps the sign of a negative zero (`"-0"`); this library has no negative zero.
  - `NumberStyles` other than `Number`, other cultures and `IFormatProvider` are not in this step (the text model, later in Phase 1).
- `GetBits` and the bit constructors, in Rust, Python and TypeScript. Nothing existing changes.
  - `get_bits()` / `getBits()` / `to_bits()` returns `(lo, mid, hi, flags)`, four signed 32-bit integers as `decimal.GetBits` does
    (the scale in bits 16 to 23 of `flags`, the sign in bit 31: `NetDecimal("-1.50").get_bits()` is `(150, 0, 0, -2147352576)`).
  - `NetDecimal.from_bits(ints)` / `NetDecimal.fromInts(ints)` / `Decimal::from_bits` is `new decimal(int[])`, and
    `from_parts(lo, mid, hi, is_negative, scale)` / `fromParts` is `new decimal(lo, mid, hi, isNegative, scale)`. The scale is kept as given.
    Flags with a bit set other than the scale and the sign, or a scale above 28, raise `ValueError` (TypeScript `RangeError`, Rust
    `Error::Bits`, "Value was invalid."); a scale above 28 in `from_parts` raises `ValueError` ("Scale must be between 0 and 28.").
  - Checked against 300,000 inputs on each of .NET 3.1, 5, 6, 7, 8, 9, 10 and 11 (all eight runtimes behave the same): 0 differences,
    apart from the known one below. 23,500 recorded vectors (`tests/data/bits_vectors.txt.gz`) replay in Python (both backends) and Node.
  - Known difference: .NET keeps the sign of a negative zero (`new decimal(0, 0, 0, true, 2)` has the sign bit set); this library has no
    negative zero, so the bits of that value come back without it.
- Conversions out of a decimal, as `System.Decimal` does them, in Rust, Python and TypeScript. Nothing existing changes.
  - Integers (truncate towards zero, `OverflowError` outside the range, as `OverflowException`): Python `to_byte`, `to_sbyte`,
    `to_int16`, `to_uint16`, `to_int32`, `to_uint32`, `to_int64`, `to_uint64`; TypeScript `toByte` ... `toUInt64` (`number`, and
    `bigint` for the 64-bit ones); Rust `to_u8` ... `to_u64`. `Convert.ToInt32` rounds to even first: use `d.round().to_int32()`.
  - `to_double` / `toDouble` / `to_f64` (`decimal.ToDouble`, bit for bit) and `to_single` / `toSingle` / `to_f32` (`ToSingle`).
    They take the same `dotnet` argument as `from_double` (default 9): measured on real runtimes (110,000 conversions each),
    .NET Core 3.1 to 10 compute `(low 64 bits + high 32 bits * 2**64) / 10**scale` in double, which is not always the nearest
    double; **.NET 11 returns the nearest double**, so `dotnet=11` or more gives that (Rust `to_f64_exact`).
  - Python: `int(d)` (truncated, no limit but the 96 bits) and `float(d)`.
  - Checked against 1,100,000 conversions on real .NET 8 and 110,000 on each of .NET Core 3.1, 5 to 11: 0 differences, apart from the
    two known ones below. Recorded vectors (`tests/data/convert_vectors.txt.gz`, from .NET 9 and 11) replay in Python (both
    backends) and Node.
  - Known differences: a negative zero (.NET keeps the sign of `-0.0m`, `ToDouble` gives `-0.0`; this library has no negative zero,
    it gives `0.0`); and on .NET Core 3.1 to 8 on an x64 machine without AVX-512 the runtime converts the low 64 bits of a mantissa of
    2**63 or more to `double` with two roundings (about 1 in 1,000 random 96-bit values, at most one unit in the last place; .NET 9
    and later, ARM64 and AVX-512 machines round once, as this library does).
- Sign, predicates, min and max, as `System.Decimal` does them, in Rust, Python and TypeScript. Nothing existing changes.
  - `sign()`, `is_integer()`, `is_negative()`, `is_positive()` (`true` for zero, as .NET), `is_even_integer()`, `is_odd_integer()`,
    `is_canonical()` (`1.0` and `0.00` are not canonical, `10` and `1.5` are); `min(a, b)`, `max(a, b)`, `min_magnitude(a, b)`,
    `max_magnitude(a, b)` (static); `clamp(low, high)` (`ValueError` / `RangeError` when `low` is above `high`); `copy_sign(sign)`;
    constants `ZERO`, `ONE`, `MINUS_ONE` next to `MAX_VALUE` and `MIN_VALUE`. TypeScript: the same in camel case. Rust: `Decimal::sign`,
    `is_*`, `min`, `max`, `clamp` (new `Error::Range`), `copy_sign`, `abs`, `ONE`, `MINUS_ONE`.
  - The scale of a tie is the one .NET gives: `min(1.0, 1.00)` is `1.00` (the second operand), `max(1.0, 1.00)` is `1.0` (the first).
  - Which .NET has them: `Math.Min`, `Max`, `Clamp`, `Sign` exist on every runtime from .NET Core 3.1; the others (`IsInteger`, `IsNegative`,
    `IsPositive`, `IsEvenInteger`, `IsOddInteger`, `IsCanonical`, `MinMagnitude`, `MaxMagnitude`, `CopySign`) were added in .NET 7. Answers are
    identical on every runtime that has the member.
  - Checked against 260,000 calls on real .NET 8 and 26,000 on each of .NET Core 3.1, 5 to 7, 9 to 11: 0 differences, apart from the
    known one below. Recorded vectors (`tests/data/member_vectors.txt.gz`) replay in Python (both backends) and Node. A fuzz target
    (`fuzz_members`) and, for the conversions of the previous entry, `fuzz_convert` run weekly.
  - Known difference: a negative zero. .NET keeps the sign of `-0m`, so `IsNegative(-0m)` is `true`, `IsPositive(-0m)` is `false` and
    `CopySign(x, -0m)` copies a minus; this library has no negative zero (a zero is positive, `IsNegative(0)` is `false`).

### Fixed

- Pure-Python backend only (the compiled backend and TypeScript were right): the scale of a zero product (`0 * 1.5` gave `0.0`, .NET gives `0`;
  the rule of the runtime is now ported), the scale of a quotient that rounds to zero or to a short value, and `1 % 1.0000000000000000000000000001`
  (`abs` rounded the divisor, so the result came back with 28 zeros). Checked against 2,000,000 operations on .NET 8 and 400,000 on each of .NET
  Core 3.1, 5, 6, 7, 9, 10, 11: Rust, both Python backends and TypeScript differ only on the `%` of extreme operands (decision D20, where .NET is
  inexact). The recorded-vector tests (`test_vectors.py`, `vectors.test.ts`) now fail on any difference of text, not just any difference of value.
- Pure-Python backend only (platforms without a wheel; the compiled backend was right): `-x` and `abs(x)` rounded a 29-digit value to
  28 digits (`abs(MIN_VALUE)` gave `79228162514264337593543950340`). They no longer go through the 28-digit context.

## [1.3.4] - 2026-12-21

## [1.3.3] - 2026-12-20

### Fixed (result changed)

- `from_double` / `fromDouble`: the exact `(decimal)double` cast now starts at `dotnet=11`, not `dotnet=10`. Measured on real runtimes
  (300,000 doubles each): .NET Core 3.1, 5, 6, 7, 8, 9 and **10** give the 15-digit cast; the exact value first appears in .NET 11.
  **Before:** `from_double(0.1, dotnet=10)` returned `0.1000000000000000055511151231`. **Now:** it returns `0.1`, as .NET 10 does.
  `dotnet=11` and above are exact. The default (`dotnet=9`) and every value below 10 are unchanged, and the signature is unchanged.

## [1.3.2] - 2026-12-20

## [1.3.1] - 2026-12-19

## [1.3.0] - 2026-12-19

## [1.2.5] - 2026-12-18

## [1.2.4] - 2026-12-18

## [1.2.3] - 2026-12-17

- No code change. All npm packages are published from GitHub with trusted publishing.

## [1.2.2] - 2026-12-17

- No code change. The first release published to npm from GitHub (the two arm64 Linux packages of this version were published by hand).

## [1.2.1] - 2026-12-17

- No code change. PyPI and crates.io only; not published to npm. Adds `make version` to set the version number in every file.

## [1.2.0] - 2026-12-17

### Security

- `netdecimal-core`: the hidden `fit_big` no longer allocates `10^s` for a huge `s`; the result (zero) is decided without it.

### Added

- TypeScript / Node package (`node/`): the arithmetic and the `wire` JSON of the Python package through napi-rs, for Node 22.12 or later.
- `tools/wire_oracle` and `tools/parity`: comparison with the real Newtonsoft.Json and .NET; recorded answers in `tests/data/wire-dotnet.tsv.gz`.

### Changed

- `netdecimal-core` uses `num-bigint` 0.5 (its types appear in the hidden `fit_big`); `criterion` 0.8. GitHub Actions are pinned to commits.

### Fixed

- `netdecimal.wire.dumps` writes a `NetDecimal` of scale 0 as Newtonsoft.Json writes a `decimal`: `100.0`, not `100`. The API, `str()` and the arithmetic are unchanged; the JSON bytes of whole-number decimals change.
- `netdecimal.wire.dumps` writes a `float` from 1E+15 up to 1E+17 in fixed notation, as .NET Core 3.0 and later do (`1000000000000000.0`, not `1E+15`).
- `netdecimal.wire.dumps` breaks a tie of the last digit of a `float` to the even digit, as .NET does (`1216769381337202.2`, not `...202.3`).

## [1.1.0] - 2026-12-14

- `netdecimal-core` is unchanged apart from its version (all packages are released with the same number).
- `netdecimal.wire`: JSON as .NET writes it, in safe Rust only (`forbid(unsafe_code)` on the module; no direct CPython C calls). `dumps(tree) -> bytes` is byte-identical to Newtonsoft.Json default output (decimals keep their scale, doubles as `1E-05`, ISO 8601 dates, Newtonsoft string escaping, integers of any size, `Raw` text); an unknown type raises `TypeError` and is counted. `loads(data)` reads numbers with a fraction or an exponent as exact `NetDecimal`. `shadow(old_bytes, tree)` compares against another encoder.

## [1.0.0] - 2026-12-11

First public release.

- `netdecimal-core` (Rust crate): the .NET `System.Decimal` arithmetic: parse, add, sub, mul, div, rem, round, truncate, floor, ceiling, conversion from `f64` (.NET 9 and earlier mode, and the exact .NET 10 mode).
- `netdecimal` (Python package): `NetDecimal` with a compiled Rust backend and a pure-Python reference with identical results.
- Wheels for Linux (x86_64, aarch64; glibc and musl) and Windows (x86_64, arm64). One `abi3` wheel per platform covers Python 3.11 and later.
