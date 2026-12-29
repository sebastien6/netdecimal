/**
 * JSON as .NET writes it: `dumps` matches Newtonsoft.Json with default settings, `loads` keeps decimals exact.
 *
 * | JavaScript | written as the .NET |
 * |---|---|
 * | `NetDecimal` | `decimal` (`1.50`, `100.0`) |
 * | `number`, safe integer | `int` / `long` (`100`) |
 * | other `number`, `new Double(100)` | `double` (`0.1`, `1E-05`, `100.0`) |
 * | `bigint` | `long` / `BigInteger` |
 * | `NetDateTime` | `DateTime` (no zone or `Z`) or `DateTimeOffset` (`+HH:MM`) |
 * | `Date` | `DateTime` in UTC (`Z`, milliseconds) |
 * | `NetDate` | a date at midnight, or `yyyy-MM-dd` with `dates: "date"` |
 * | plain object, `Map`, array | object, dictionary, list |
 *
 * A plain object lists integer-like keys (`"2"`, `"10"`) first; use a `Map` when the order of such keys matters.
 * Anything else (`undefined`, class instances, `Set`...) throws a `TypeError` and is counted.
 *
 * @module
 */
import * as native from "../native/index.js";
import { translate } from "./errors.js";
import { fromBits, NetDecimal } from "./index.js";

/** JSON text already formatted, inserted as is (not validated). */
export class Raw {
  constructor(readonly text: string) {
    if (typeof text !== "string") throw new TypeError("Raw needs a string");
  }
}

/** A `double`, for a whole number that .NET writes with `.0` (JavaScript cannot tell `1` from `1.0`). */
export class Double {
  constructor(readonly value: number) {
    if (typeof value !== "number") throw new TypeError("Double needs a number");
  }
}

function inRange(name: string, value: number, low: number, high: number): number {
  if (!Number.isInteger(value) || value < low || value > high) throw new RangeError(`${name} must be from ${low} to ${high}`);
  return value;
}

function daysIn(year: number, month: number): number {
  if (month === 2) return year % 4 === 0 && (year % 100 !== 0 || year % 400 === 0) ? 29 : 28;
  return [4, 6, 9, 11].includes(month) ? 30 : 31;
}

function checkDate(year: number, month: number, day: number): void {
  inRange("year", year, 1, 9999);
  inRange("month", month, 1, 12);
  inRange("day", day, 1, daysIn(year, month));
}

/** A calendar date (`DateOnly`). */
export class NetDate {
  constructor(
    readonly year: number,
    readonly month: number,
    readonly day: number,
  ) {
    checkDate(year, month, day);
  }
}

export interface DateTimeParts {
  year: number;
  month: number;
  day: number;
  hour?: number;
  minute?: number;
  second?: number;
  /** Fraction of the second in .NET ticks of 100 ns (0 to 9,999,999). */
  ticks?: number;
  /** `null` (default): no zone. `"Z"`: `DateTimeKind.Utc`. A number: `DateTimeOffset`, in minutes. */
  offset?: null | "Z" | number;
}

/** A `DateTime` or `DateTimeOffset` with the 100 ns precision and the zone that `Date` cannot hold. */
export class NetDateTime {
  readonly year: number;
  readonly month: number;
  readonly day: number;
  readonly hour: number;
  readonly minute: number;
  readonly second: number;
  readonly ticks: number;
  readonly offset: null | "Z" | number;

  constructor(parts: DateTimeParts) {
    const { year, month, day, hour = 0, minute = 0, second = 0, ticks = 0, offset = null } = parts;
    checkDate(year, month, day);
    this.year = year;
    this.month = month;
    this.day = day;
    this.hour = inRange("hour", hour, 0, 23);
    this.minute = inRange("minute", minute, 0, 59);
    this.second = inRange("second", second, 0, 59);
    this.ticks = inRange("ticks", ticks, 0, 9_999_999);
    this.offset = offset === null || offset === "Z" ? offset : inRange("offset", offset, -840, 840);
  }
}

export interface DumpsOptions {
  /** How a `NetDate` is written: at midnight (default) or `yyyy-MM-dd`. */
  dates?: "datetime" | "date";
  /**
   * Major version of the .NET runtime to imitate (default 9). Only 3 (.NET Core 3.0 and 3.1) differs: it writes some large doubles
   * (between 1e16 and 1e25, about 1 in 300) with 16 or 17 digits where every later version writes the shortest text.
   */
  dotnet?: number;
  /**
   * `"newtonsoft"` (default) writes what Newtonsoft.Json writes; `"stj"` what System.Text.Json writes with its default encoder (ASCII only,
   * a double without `.0`). In that style a value .NET refuses (NaN, an infinity, an integer of more than 64 bits, 64 levels of nesting)
   * throws a `RangeError`.
   */
  style?: "newtonsoft" | "stj";
  /** `JsonNumberHandling.WriteAsString`: every number is written as a string (`style: "stj"` only). */
  numbersAsStrings?: boolean;
}

export interface LoadsOptions {
  /** Numbers with a fraction or an exponent: `NetDecimal` from the exact text (default), or `number`. */
  numbers?: "decimal" | "float";
  /** JSON objects as plain objects (default) or as `Map`, which keeps the order of integer-like keys. */
  objects?: "object" | "map";
  /**
   * `"newtonsoft"` (default) reads what Newtonsoft.Json reads; `"stj"` what `Utf8JsonReader` reads with its default options: a byte order mark is refused,
   * at most 64 nested arrays or objects, a lone surrogate in a string is refused, and a number with a fraction or exponent is rounded as `GetDecimal` rounds.
   */
  style?: "newtonsoft" | "stj";
}

let unknownTypes = 0;

export const unknownTypeCount = (): number => unknownTypes;

export function resetUnknownTypeCount(): void {
  unknownTypes = 0;
}

function unknown(what: string): never {
  unknownTypes += 1;
  throw new TypeError(`${what} is not JSON serializable`);
}

function dateTime(
  year: number,
  month: number,
  day: number,
  hour: number,
  minute: number,
  second: number,
  ticks: number,
  offset: null | "Z" | number,
): number[] {
  const zone = offset === null ? 0 : offset === "Z" ? 1 : 2;
  return [3, year, month, day, hour, minute, second, ticks, zone, typeof offset === "number" ? offset : 0];
}

// Says what a value that is neither a primitive nor an array is: null for a plain object, the bits of a decimal, or [kind, ...].
function lower(value: unknown): unknown {
  if (value !== null && typeof value === "object") {
    const prototype = Object.getPrototypeOf(value) as unknown;
    if (prototype === Object.prototype || prototype === null) return null;
    if (value instanceof NetDecimal) return value.bits;
    if (value instanceof Map) {
      return [5, Array.from(value, ([k, v]) => (typeof k === "string" ? [k, v] : unknown(`Map key of type ${typeof k}`)))];
    }
    if (value instanceof NetDateTime) {
      return dateTime(value.year, value.month, value.day, value.hour, value.minute, value.second, value.ticks, value.offset);
    }
    if (value instanceof Date) {
      const year = value.getUTCFullYear();
      if (!(year >= 1 && year <= 9999)) throw new RangeError("invalid Date, or a year outside 1 to 9999");
      return dateTime(
        year,
        value.getUTCMonth() + 1,
        value.getUTCDate(),
        value.getUTCHours(),
        value.getUTCMinutes(),
        value.getUTCSeconds(),
        value.getUTCMilliseconds() * 10_000,
        "Z",
      );
    }
    if (value instanceof NetDate) return [4, value.year, value.month, value.day];
    if (value instanceof Raw) return [1, value.text];
    if (value instanceof Double) return [2, value.value];
    return unknown(`object of type ${value.constructor?.name ?? "unknown"}`);
  }
  return unknown(`value of type ${typeof value}`);
}

/** The bytes Newtonsoft.Json writes (compact, UTF-8, insertion order); with `style: "stj"` the bytes System.Text.Json writes. */
export function dumps(tree: unknown, options: DumpsOptions = {}): Buffer {
  const { dates = "datetime", dotnet = 9, style = "newtonsoft", numbersAsStrings = false } = options;
  if (style !== "newtonsoft" && style !== "stj") throw new RangeError("style must be 'newtonsoft' or 'stj'");
  if (numbersAsStrings && style !== "stj") throw new RangeError("numbersAsStrings needs style: 'stj'");
  if (dates !== "datetime" && dates !== "date") throw new RangeError("dates must be 'datetime' or 'date'");
  if (!Number.isInteger(dotnet) || dotnet < 1) throw new RangeError("dotnet is a major version number (4 for .NET Framework, 6, 8, 9, 10...)");
  try {
    return native.dumps(tree, dates === "date", dotnet === 3, style === "stj", numbersAsStrings, lower);
  } catch (error) {
    throw translate(error);
  }
}

const toBigInt = (text: string): bigint => BigInt(text);
const toMap = (pairs: unknown[]): Map<unknown, unknown> => new Map(pairs as [unknown, unknown][]);

/**
 * Parses JSON. Integers become `number` when safe and `bigint` otherwise; numbers with a fraction or an exponent become
 * `NetDecimal`. `NaN` and `Infinity` are refused, a repeated key keeps the last value, dates stay strings.
 */
export function loads(data: string | Uint8Array, options: LoadsOptions = {}): unknown {
  const { numbers = "decimal", objects = "object", style = "newtonsoft" } = options;
  if (style !== "newtonsoft" && style !== "stj") throw new RangeError("style must be 'newtonsoft' or 'stj'");
  if (numbers !== "decimal" && numbers !== "float") throw new RangeError("numbers must be 'decimal' or 'float'");
  if (objects !== "object" && objects !== "map") throw new RangeError("objects must be 'object' or 'map'");
  let input: string | Buffer;
  if (typeof data === "string") input = data;
  else if (data instanceof Uint8Array) input = Buffer.from(data.buffer, data.byteOffset, data.byteLength);
  else throw new TypeError("loads() takes a string or bytes");
  try {
    return native.loads(input, numbers === "float", style === "stj", fromBits, toBigInt, objects === "map" ? toMap : undefined);
  } catch (error) {
    throw translate(error);
  }
}

let mismatches = 0;
let warn: (message: string) => void = (message) => console.warn(message);

export const shadowMismatchCount = (): number => mismatches;

export function resetShadowMismatchCount(): void {
  mismatches = 0;
}

/** Where `shadow` reports a difference (default `console.warn`). */
export function setShadowLogger(logger: (message: string) => void): void {
  warn = logger;
}

/** Compares `dumps(tree)` with the bytes of the encoder being replaced; counts and reports a difference. Never throws. */
export function shadow(oldBytes: Uint8Array, tree: unknown, options: DumpsOptions = {}): boolean {
  let fresh: Buffer;
  try {
    fresh = dumps(tree, options);
  } catch (error) {
    mismatches += 1;
    warn(`wire shadow: dumps failed: ${String(error)}`);
    return false;
  }
  if (fresh.equals(oldBytes)) return true;
  mismatches += 1;
  let n = 0;
  while (n < fresh.length && n < oldBytes.length && fresh[n] === oldBytes[n]) n += 1;
  const show = (b: Uint8Array) => JSON.stringify(Buffer.from(b.subarray(Math.max(0, n - 40), n + 40)).toString());
  warn(`wire shadow: difference at byte ${n} (old ${oldBytes.length} bytes, new ${fresh.length}): old=${show(oldBytes)} new=${show(fresh)}`);
  return false;
}
