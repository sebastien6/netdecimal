/**
 * netdecimal: the arithmetic of .NET `System.Decimal` (no .NET needed). All arithmetic runs in Rust (`netdecimal-core`).
 *
 * A value is immutable. JavaScript has no operator overloading: use `add`, `sub`, `mul`, `div`, `rem`, `lt`, `equals`...
 * `a + b` and `a < b` throw a `TypeError` instead of silently concatenating or comparing text.
 *
 * @module
 */
import * as native from "../native/index.js";
import { DivideByZeroError, FormatError, OverflowError, translate } from "./errors.js";

export { DivideByZeroError, FormatError, OverflowError };

/** What a decimal can be built from. A `number` must be a safe integer: a fraction would already have lost digits. */
export type Operand = NetDecimal | string | bigint | number;

/** The two modes of `Math.Round` that matter: `ToEven` (the .NET default) and `AwayFromZero`. */
export const MidpointRounding = Object.freeze({ ToEven: "even", AwayFromZero: "away" } as const);
export type MidpointRounding = (typeof MidpointRounding)[keyof typeof MidpointRounding];

const LIMIT = 1n << 96n;
const MAGNITUDE = LIMIT - 1n;
const SIGN = 1n << 104n;
const INSPECT = Symbol.for("nodejs.util.inspect.custom");

function run<T>(f: () => T, text?: string): T {
  try {
    return f();
  } catch (error) {
    throw translate(error, text);
  }
}

function ofInteger(value: bigint): bigint {
  const magnitude = value < 0n ? -value : value;
  if (magnitude >= LIMIT) throw new OverflowError("Value was either too large or too small for a Decimal.");
  return value < 0n ? magnitude | SIGN : magnitude;
}

function bitsOf(value: unknown): bigint {
  if (value instanceof NetDecimal) return value.bits;
  switch (typeof value) {
    case "string":
      return run(() => native.parse(value), value);
    case "bigint":
      return ofInteger(value);
    case "number":
      if (!Number.isSafeInteger(value))
        throw new TypeError("build a NetDecimal from text, a bigint or a safe integer, never from a float");
      return ofInteger(BigInt(value));
    default:
      throw new TypeError(`cannot build a NetDecimal from ${value === null ? "null" : typeof value}`);
  }
}

// Set by the static block of the class: wraps bits that the native module produced, without checking them again.
let wrap: (bits: bigint) => NetDecimal;

/**
 * An immutable decimal with the arithmetic of .NET `System.Decimal`: a 96-bit magnitude and a scale from 0 to 28.
 *
 * @example new NetDecimal("1.50").mul(2).toString() // "3.00"
 */
export class NetDecimal {
  #bits: bigint;

  static {
    wrap = (bits) => {
      const value = new NetDecimal(0);
      value.#bits = bits;
      return value;
    };
  }

  /** From text, a `bigint`, a safe integer or another value; `OverflowError` beyond 96 bits, `FormatError` for bad text. */
  constructor(value: Operand = 0) {
    this.#bits = bitsOf(value);
  }

  /**
   * The `(decimal)double` cast of .NET. Below `dotnet: 11` (default 9, also .NET Framework and every .NET up to 10) the double is rounded to 15
   * significant digits; from 11 on the cast is exact. `OverflowError` for NaN, the infinities and 2**96 or more.
   */
  static fromDouble(value: number | bigint, options: { dotnet?: number } = {}): NetDecimal {
    const { dotnet = 9 } = options;
    if (typeof value !== "number" && typeof value !== "bigint")
      throw new TypeError(`fromDouble needs a number or a bigint, not ${typeof value}`);
    if (!Number.isInteger(dotnet)) throw new TypeError("dotnet must be an integer");
    if (dotnet < 1) throw new RangeError("dotnet is a major version number (4 for .NET Framework, 6, 8, 9, 10...)");
    return wrap(run(() => native.fromDouble(Number(value), dotnet >= 11)));
  }

  /** The representation: magnitude (bits 0 to 95), scale (96 to 103), sign (104), as `decimal.GetBits` holds it. */
  get bits(): bigint {
    return this.#bits;
  }

  /** Number of digits after the decimal point (0 to 28). */
  get scale(): number {
    return Number((this.#bits >> 96n) & 0xffn);
  }

  isZero(): boolean {
    return (this.#bits & MAGNITUDE) === 0n;
  }

  /** `this + other`; the scale is the larger of the two. */
  add(other: Operand): NetDecimal {
    const b = bitsOf(other);
    return wrap(run(() => native.add(this.#bits, b)));
  }

  sub(other: Operand): NetDecimal {
    const b = bitsOf(other);
    return wrap(run(() => native.sub(this.#bits, b)));
  }

  /** `this * other`; the scales add up, capped at 28 (half to even). */
  mul(other: Operand): NetDecimal {
    const b = bitsOf(other);
    return wrap(run(() => native.mul(this.#bits, b)));
  }

  /** `this / other` to 28 digits, trailing zeros removed as .NET does. */
  div(other: Operand): NetDecimal {
    const b = bitsOf(other);
    return wrap(run(() => native.div(this.#bits, b)));
  }

  /** Remainder with the sign of `this`. */
  rem(other: Operand): NetDecimal {
    const b = bitsOf(other);
    return wrap(run(() => native.rem(this.#bits, b)));
  }

  neg(): NetDecimal {
    return wrap(run(() => native.negate(this.#bits)));
  }

  abs(): NetDecimal {
    return (this.#bits & SIGN) === 0n ? this : this.neg();
  }

  /** -1, 0 or 1 by value (the scale is ignored). */
  compareTo(other: Operand): number {
    const b = bitsOf(other);
    return run(() => native.compare(this.#bits, b));
  }

  /** Equality by value; `false` for anything that cannot be a decimal. */
  equals(other: unknown): boolean {
    let b: bigint;
    try {
      b = bitsOf(other);
    } catch {
      return false;
    }
    return run(() => native.compare(this.#bits, b)) === 0;
  }

  lt(other: Operand): boolean {
    return this.compareTo(other) < 0;
  }

  le(other: Operand): boolean {
    return this.compareTo(other) <= 0;
  }

  gt(other: Operand): boolean {
    return this.compareTo(other) > 0;
  }

  ge(other: Operand): boolean {
    return this.compareTo(other) >= 0;
  }

  /** `Math.Round(value, decimals, mode)`; no digit is added when `decimals` is at least the scale. */
  round(decimals = 0, mode: MidpointRounding = MidpointRounding.ToEven): NetDecimal {
    if (!Number.isInteger(decimals) || decimals < 0 || decimals > 28) throw new RangeError("decimals must be between 0 and 28");
    return wrap(run(() => native.round(this.#bits, decimals, mode === MidpointRounding.AwayFromZero)));
  }

  /** `Math.Truncate`. */
  truncate(): NetDecimal {
    return wrap(run(() => native.integral(this.#bits, 0)));
  }

  /** `Math.Floor`. */
  floor(): NetDecimal {
    return wrap(run(() => native.integral(this.#bits, 1)));
  }

  /** `Math.Ceiling`. */
  ceiling(): NetDecimal {
    return wrap(run(() => native.integral(this.#bits, 2)));
  }

  /** Text in the invariant culture with all its decimals. */
  toString(): string {
    return run(() => native.format(this.#bits));
  }

  /** A string: `JSON.stringify` cannot keep a decimal. Use `netdecimal/wire` to write it as a number. */
  toJSON(): string {
    return this.toString();
  }

  /** The same text for equal values (`1.5` and `1.50`), to use as a key of a `Map` or a `Set`. */
  hashKey(): string {
    const text = this.toString();
    let end = text.length;
    if (text.includes(".")) {
      while (text[end - 1] === "0") end -= 1;
      if (text[end - 1] === ".") end -= 1;
    }
    const short = text.slice(0, end);
    return short === "-0" ? "0" : short;
  }

  [Symbol.toPrimitive](hint: string): string {
    if (hint === "string") return this.toString();
    throw new TypeError("a NetDecimal has no number value: use add, sub, mul, div, compareTo... or toString()");
  }

  [INSPECT](): string {
    return `NetDecimal('${this.toString()}')`;
  }
}

/** For `netdecimal/wire`. */
export const fromBits = (bits: bigint): NetDecimal => wrap(bits);

export const MAX_VALUE = new NetDecimal("79228162514264337593543950335");
export const MIN_VALUE = new NetDecimal("-79228162514264337593543950335");

/** Left-to-right sum, every partial sum fitted as .NET does (`Enumerable.Sum`): one native call. Empty gives 0. */
export function total(values: Iterable<Operand>): NetDecimal {
  const bits = Array.from(values, bitsOf);
  return wrap(run(() => native.total(bits)));
}

/** The sum divided by the number of items (`Enumerable.Average`); `RangeError` when empty. */
export function mean(values: Iterable<Operand>): NetDecimal {
  const bits = Array.from(values, bitsOf);
  if (bits.length === 0) throw new RangeError("sequence contains no elements");
  return wrap(run(() => native.mean(bits)));
}

/** Dot product: the products, each fitted, added left to right. `RangeError` when the lengths differ. */
export function dot(xs: Iterable<Operand>, ys: Iterable<Operand>): NetDecimal {
  const a = Array.from(xs, bitsOf);
  const b = Array.from(ys, bitsOf);
  if (a.length !== b.length) throw new RangeError("sequences have different lengths");
  return wrap(run(() => native.dot(a, b)));
}
