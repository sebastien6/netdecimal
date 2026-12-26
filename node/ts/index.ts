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

/** The modes of `Math.Round` (.NET Core 3.0 and later): `ToEven` (the .NET default), `AwayFromZero`, and the directed `ToZero`, `ToNegativeInfinity`, `ToPositiveInfinity`. */
export const MidpointRounding = Object.freeze({
  ToEven: "even",
  AwayFromZero: "away",
  ToZero: "zero",
  ToNegativeInfinity: "down",
  ToPositiveInfinity: "up",
} as const);
export type MidpointRounding = (typeof MidpointRounding)[keyof typeof MidpointRounding];
const ROUNDING_CODES: Record<string, number> = { even: 0, away: 1, zero: 2, down: 3, up: 4 };

/** `System.Globalization.NumberStyles` (the values of .NET), combined with `|`. `AllowHexSpecifier` is refused for a decimal. */
export const NumberStyles = Object.freeze({
  None: 0,
  AllowLeadingWhite: 0x1,
  AllowTrailingWhite: 0x2,
  AllowLeadingSign: 0x4,
  AllowTrailingSign: 0x8,
  AllowParentheses: 0x10,
  AllowDecimalPoint: 0x20,
  AllowThousands: 0x40,
  AllowExponent: 0x80,
  AllowCurrencySymbol: 0x100,
  AllowHexSpecifier: 0x200,
  Integer: 0x7,
  Number: 0x6f,
  Float: 0xa7,
  Currency: 0x17f,
  Any: 0x1ff,
} as const);

/** How `parse` and `tryParse` read a text. */
export interface ParseOptions {
  /** `NumberStyles` flags (default `NumberStyles.Number`: white space and one sign around the digits, a point and group separators). */
  styles?: number;
  /** A culture of the table: `""` (invariant, the default), `en-US`, `en-GB`, `fr-FR`, `de-DE`, `es-ES`, `it-IT`, `pt-BR` or `ja-JP`, as ICU 74 writes them. */
  culture?: string;
  /** The major .NET version to imitate (default 9, which covers .NET Core 3.1 to 10; from 11 a space, U+00A0 and U+202F match each other as separators). */
  dotnet?: number;
}

function parseSettings(options: ParseOptions): [number, string, number] {
  const { styles = NumberStyles.Number, culture = "", dotnet = 9 } = options;
  if (!Number.isInteger(styles) || styles < 0 || styles > 0x7fffffff) throw new RangeError("styles must be NumberStyles flags a decimal can use");
  if (typeof culture !== "string") throw new TypeError("culture must be a string");
  if (!Number.isInteger(dotnet) || dotnet < 1) throw new RangeError("dotnet is a major version number (4 for .NET Framework, 6, 8, 9, 10...)");
  return [styles, culture, dotnet];
}

const LIMIT = 1n << 96n;
const MAGNITUDE = LIMIT - 1n;
const SIGN = 1n << 104n;
const INSPECT = Symbol.for("nodejs.util.inspect.custom");
const SAFE = Number.MAX_SAFE_INTEGER;
const SAFE_BIG = BigInt(SAFE);
// 10**0 to 10**28 as doubles: exact up to 10**22, and a product with one of them is only used when it stays below 2**53
const P10: number[] = Array.from({ length: 29 }, (_, i) => Number(`1e${i}`));
const SCALED: bigint[] = Array.from({ length: 29 }, (_, i) => BigInt(i) << 96n);
const SPLITTER = 134217729; // 2**27 + 1, Veltkamp's constant for splitting a double in two halves of 26 bits
const BELOW_2_96 = 7.9e28; // a product under this (as a double) is under 2**96 (7.9228...e28) whatever the rounding of the double
// 2**96 = 79228162514264 * 10**15 + 337593543950336, the limit of a quotient held as two decimal halves
const LIMIT_HIGH = 79228162514264;
const LIMIT_LOW = 337593543950336;
const LIMIT_DOUBLE = 7.922816251426434e28;
const TEN: number[] = Array.from({ length: 61 }, (_, i) => Number(`1e${i}`)); // 10**0 to 10**60, only estimates above 10**22
const SIMPLE = /^(-?)(\d{1,15})(?:\.(\d{1,15}))?$/;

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
      if (!Number.isSafeInteger(value)) throw new TypeError("build a NetDecimal from text, a bigint or a safe integer, never from a float");
      return ofInteger(BigInt(value));
    default:
      throw new TypeError(`cannot build a NetDecimal from ${value === null ? "null" : typeof value}`);
  }
}

// Set by the static block of the class: wraps bits that the native module produced, without checking them again.
let wrap: (bits: bigint) => NetDecimal;
// Builds a value from a magnitude below 2**53, a scale and a sign (a zero is never negative), with no native call.
let make: (m: number, s: number, n: boolean) => NetDecimal;
let makeProduct: (a: number, b: number, s: number, n: boolean) => NetDecimal;
let makeQuotient: (high: number, low: number, s: number, n: boolean) => NetDecimal;
let making = false;

// The rounding error of `high = a * b` for two integers below 2**53, so that `high + lowOf(a, b, high)` is the exact product (Dekker's two-product).
function lowOf(a: number, b: number, high: number): number {
  const ca = SPLITTER * a;
  const ah = ca - (ca - a);
  const al = a - ah;
  const cb = SPLITTER * b;
  const bh = cb - (cb - b);
  const bl = b - bh;
  return al * bl - (high - ah * bh - al * bh - ah * bl);
}

/**
 * `a * b` divided by `p` (a power of ten up to 10**15) and rounded by `code` (the mode of `round`), when the quotient is below 2**53; otherwise -1.
 * The product is worked out exactly as two doubles, the quotient is estimated and corrected until the remainder is in `[0, p)`.
 */
function roundProduct(a: number, b: number, p: number, negative: boolean, code: number): number {
  const high = a * b;
  let q = Math.floor(high / p);
  if (q > SAFE - 2) return -1;
  // remainder = a * b - q * p, each product exact as two doubles
  const qh = q * p;
  let rest = high - qh + (lowOf(a, b, high) - lowOf(q, p, qh));
  while (rest < 0) {
    q -= 1;
    rest += p;
  }
  while (rest >= p) {
    q += 1;
    rest -= p;
  }
  const twice = rest * 2;
  let up: boolean;
  switch (code) {
    case 1:
      up = twice >= p;
      break;
    case 2:
      up = false;
      break;
    case 3:
      up = negative && rest > 0;
      break;
    case 4:
      up = !negative && rest > 0;
      break;
    default:
      up = twice > p || (twice === p && q % 2 === 1);
  }
  return up ? q + 1 : q;
}

let stepRest = 0;
/** `floor(r * p / d)` for integers `r < d <= 2**52` and `p <= 10**15`, the remainder left in `stepRest` (the product is worked out exactly as two doubles). */
function step(r: number, p: number, d: number): number {
  const high = r * p;
  let q = Math.floor(high / d);
  const qh = q * d;
  let rest = high - qh + (lowOf(r, p, high) - lowOf(q, d, qh));
  while (rest < 0) {
    q -= 1;
    rest += d;
  }
  while (rest >= d) {
    q += 1;
    rest -= d;
  }
  stepRest = rest;
  return q;
}

/**
 * `a / b` of .NET for two magnitudes below 2**53 (`b` below 2**52) and their scales, or null when this shortcut does not apply (the caller then asks the
 * native core, which gives the same answer, an overflow or a rounding too close to call included). The quotient is worked out digit chunks by digit chunks
 * as `high * 10**15 + low`, rounded to the nearest even digit as the Rust division does, and stripped of the trailing zeros it did not get from the operands.
 */
function divide(am: number, sa: number, bm: number, sb: number, negative: boolean): NetDecimal | null {
  if (bm > 4503599627370496) return null;
  // the scale t of the result: the largest up to 28 that keeps the mantissa under 2**96, estimated with a margin and left to the native core when too close
  const ratio = am / bm;
  const shift = sb - sa;
  let t = 28;
  let j = t + shift;
  for (;;) {
    if (j < 15) return null;
    const estimate = ratio * TEN[j]!;
    if (estimate < LIMIT_DOUBLE * 0.9999999999) break;
    if (estimate <= LIMIT_DOUBLE * 1.0000000001 || t === 0) return null;
    t -= 1;
    j -= 1;
  }
  // mantissa = am * 10**j / bm: the part above the last 15 digits first, then those 15 digits, the remainder tells how to round
  let r = am % bm;
  let high = (am - r) / bm;
  let d = j - 15;
  while (d > 0 && r !== 0) {
    const k = Math.min(d, 15);
    const p = TEN[k]!;
    high = high * p + step(r, p, bm);
    r = stepRest;
    if (high > LIMIT_HIGH) return null;
    d -= k;
  }
  if (d > 0) {
    high *= TEN[d]!;
    if (high > LIMIT_HIGH) return null;
  }
  let low = step(r, 1e15, bm);
  r = stepRest;
  const twice = r * 2;
  if (twice > bm || (twice === bm && low % 2 === 1)) {
    low += 1;
    if (low === 1e15) {
      low = 0;
      high += 1;
    }
  }
  if (high > LIMIT_HIGH || (high === LIMIT_HIGH && low >= LIMIT_LOW)) return null;
  // trailing zeros go, down to the scale the operands give when the quotient is exact, otherwise down to 0
  const floor = r === 0 && sa > sb ? sa - sb : 0;
  if (t > floor && low % 10 === 0) {
    while (t - floor >= 15 && low === 0) {
      low = high;
      high = 0;
      t -= 15;
    }
    for (let k = 8; k >= 1; k >>= 1) {
      const p = TEN[k]!;
      while (t - floor >= k && low % p === 0) {
        const h = high % p;
        high = (high - h) / p;
        low = h * TEN[15 - k]! + low / p;
        t -= k;
      }
    }
  }
  const nonzero = high !== 0 || low !== 0;
  if (high === 0) return make(low, t, negative && nonzero);
  if (high <= 9 && high * 1e15 + low <= SAFE) return make(high * 1e15 + low, t, negative);
  return makeQuotient(high, low, t, negative);
}

/**
 * `a * b` divided by `d` (a power of ten from 10 to 10**15) and rounded by `code`, for the quotients that `roundProduct` leaves (2**53 and more): the
 * result is the pair `high * 10**15 + low` that `divide` builds. `a` is split as `a1 * d + a0`, so `a * b / d` is `a1 * b` (taken apart by 10**15)
 * plus `a0 * b / d`, whose remainder alone decides the rounding.
 */
function roundWide(a: number, b: number, d: number, negative: boolean, code: number, scale: number): NetDecimal {
  const a0 = a % d;
  let high = step((a - a0) / d, b, 1e15);
  let low = stepRest;
  const q = step(a0, b, d);
  const rest = stepRest;
  // q is below 2**53 and `low` below 10**15: add them in two parts so that no sum goes past 2**53
  const part = q % 1e15;
  high += (q - part) / 1e15;
  low += part;
  if (low >= 1e15) {
    low -= 1e15;
    high += 1;
  }
  const twice = rest * 2;
  let up: boolean;
  switch (code) {
    case 1:
      up = twice >= d;
      break;
    case 2:
      up = false;
      break;
    case 3:
      up = negative && rest > 0;
      break;
    case 4:
      up = !negative && rest > 0;
      break;
    default:
      up = twice > d || (twice === d && low % 2 === 1);
  }
  if (up) {
    low += 1;
    if (low === 1e15) {
      low = 0;
      high += 1;
    }
  }
  if (high === 0) return make(low, scale, negative && low !== 0);
  if (high <= 9 && high * 1e15 + low <= SAFE) return make(high * 1e15 + low, scale, negative);
  return makeQuotient(high, low, scale, negative);
}

/** The `dotnet` option as "from .NET 11 on" (exact), checked as `fromDouble` checks it. */
function dotnetExact(options: { dotnet?: number }): boolean {
  const { dotnet = 9 } = options;
  if (!Number.isInteger(dotnet)) throw new TypeError("dotnet must be an integer");
  if (dotnet < 1) throw new RangeError("dotnet is a major version number (4 for .NET Framework, 6, 8, 9, 10...)");
  return dotnet >= 11;
}

// A signed 32-bit integer (JavaScript has no int type: a fraction, NaN or a number outside the range is refused).
function int32(x: unknown): number {
  if (typeof x !== "number" || !Number.isInteger(x)) throw new TypeError("expected an integer");
  if (x < -0x80000000 || x > 0x7fffffff) throw new OverflowError("Value was either too large or too small for an int.");
  return x;
}

// The value of three signed 32-bit words (read as unsigned), a sign and a scale; a zero has no sign.
function fromWords(lo: number, mid: number, hi: number, negative: boolean, scale: number): NetDecimal {
  const magnitude = BigInt(lo >>> 0) | (BigInt(mid >>> 0) << 32n) | (BigInt(hi >>> 0) << 64n);
  return wrap(magnitude | (BigInt(scale) << 96n) | (negative && magnitude !== 0n ? 1n << 104n : 0n));
}

/**
 * An immutable decimal with the arithmetic of .NET `System.Decimal`: a 96-bit magnitude and a scale from 0 to 28.
 *
 * @example new NetDecimal("1.50").mul(2).toString() // "3.00"
 */
export class NetDecimal {
  // The value is held in one of two forms, whichever the last operation produced: `#m`, `#s`, `#n` (magnitude below 2**53, scale, sign) when
  // the magnitude is small, which is nearly always, so that add, sub, mul, compare, round and toString run here without a native call; and
  // `#bits` (the 105-bit representation the native module takes). Each is built from the other when first needed.
  #bits: bigint | null = null;
  #m = -2; // -2: not read from #bits yet; -1: too large for a double; -3: the product `#a * #b` (see `mul`); -4: the quotient `#a * 10**15 + #b` (see `divide`); otherwise the magnitude
  #s = 0;
  #n = false;
  #a = 0;
  #b = 0;

  static {
    wrap = (bits) => {
      making = true;
      const value = new NetDecimal();
      value.#bits = bits;
      return value;
    };
    makeProduct = (a, b, s, n) => {
      making = true;
      const value = new NetDecimal();
      value.#m = -3;
      value.#a = a;
      value.#b = b;
      value.#s = s;
      value.#n = n;
      return value;
    };
    makeQuotient = (high, low, s, n) => {
      making = true;
      const value = new NetDecimal();
      value.#m = -4;
      value.#a = high;
      value.#b = low;
      value.#s = s;
      value.#n = n;
      return value;
    };
    make = (m, s, n) => {
      making = true;
      const value = new NetDecimal();
      value.#m = m;
      value.#s = s;
      value.#n = n;
      return value;
    };
  }

  /** The magnitude as a number when it is below 2**53 (then `#s` and `#n` are valid), otherwise -1. */
  #small(): number {
    const m = this.#m;
    if (m !== -2) return m;
    const b = this.#bits as bigint;
    const magnitude = b & MAGNITUDE;
    if (magnitude > SAFE_BIG) {
      this.#m = -1;
      return -1;
    }
    this.#s = Number((b >> 96n) & 0xffn);
    this.#n = (b & SIGN) !== 0n;
    this.#m = Number(magnitude);
    return this.#m;
  }

  /** From text, a `bigint`, a safe integer or another value; `OverflowError` beyond 96 bits, `FormatError` for bad text. */
  constructor(value: Operand = 0) {
    if (making) {
      making = false;
      return;
    }
    if (typeof value === "number" && Number.isSafeInteger(value)) {
      this.#m = Math.abs(value);
      this.#s = 0;
      this.#n = value < 0;
      return;
    }
    if (typeof value === "string") {
      const found = SIMPLE.exec(value);
      if (found !== null && found[2]!.length + (found[3]?.length ?? 0) <= 15) {
        const fraction = found[3] ?? "";
        const m = Number(found[2] + fraction);
        this.#m = m;
        this.#s = fraction.length;
        this.#n = found[1] === "-" && m !== 0;
        return;
      }
    }
    if (value instanceof NetDecimal) {
      if (value.#small() >= 0) {
        // a small value: copy the fields, the bigint may still be absent (built on first use)
        this.#m = value.#m;
        this.#s = value.#s;
        this.#n = value.#n;
        this.#bits = value.#bits;
      } else {
        // a large value or a product: this copy is read again from its bits
        this.#bits = value.bits;
      }
      return;
    }
    this.#bits = bitsOf(value);
  }

  /**
   * The `(decimal)double` cast of .NET. Below `dotnet: 11` (default 9, also .NET Framework and every .NET up to 10) the double is rounded to 15
   * significant digits; from 11 on the cast is exact. `OverflowError` for NaN, the infinities and 2**96 or more.
   */
  static fromDouble(value: number | bigint, options: { dotnet?: number } = {}): NetDecimal {
    const { dotnet = 9 } = options;
    if (typeof value !== "number" && typeof value !== "bigint") throw new TypeError(`fromDouble needs a number or a bigint, not ${typeof value}`);
    if (!Number.isInteger(dotnet)) throw new TypeError("dotnet must be an integer");
    if (dotnet < 1) throw new RangeError("dotnet is a major version number (4 for .NET Framework, 6, 8, 9, 10...)");
    return wrap(run(() => native.fromDouble(Number(value), dotnet >= 11)));
  }

  /**
   * The `(decimal)float` cast of .NET: the number is first narrowed to a 32-bit float (`Math.fround`). Below `dotnet: 11` (default 9, also .NET
   * Framework and every .NET up to 10) the float is rounded to 7 significant digits (`fromSingle(0.1)` is `0.1`, `fromSingle(16777216)` is
   * `16777220`); from 11 on the cast is exact (`0.100000001490116119384765625`). `OverflowError` for NaN, the infinities and a number beyond the
   * float range.
   */
  static fromSingle(value: number | bigint, options: { dotnet?: number } = {}): NetDecimal {
    if (typeof value !== "number" && typeof value !== "bigint") throw new TypeError(`fromSingle needs a number or a bigint, not ${typeof value}`);
    return wrap(run(() => native.fromSingle(Number(value), dotnetExact(options))));
  }

  /** The representation: magnitude (bits 0 to 95), scale (96 to 103), sign (104), as `decimal.GetBits` holds it. */
  get bits(): bigint {
    let b = this.#bits;
    if (b === null) {
      const m = this.#m;
      const magnitude = m === -3 ? BigInt(this.#a) * BigInt(this.#b) : m === -4 ? BigInt(this.#a) * 1000000000000000n + BigInt(this.#b) : BigInt(m);
      b = magnitude | SCALED[this.#s]! | (this.#n ? SIGN : 0n);
      this.#bits = b;
    }
    return b;
  }

  /**
   * `decimal.GetBits`: `[lo, mid, hi, flags]`, four signed 32-bit integers as .NET returns them. The first three are the low, middle and high
   * 32 bits of the magnitude; `flags` holds the scale in bits 16 to 23 and the sign in bit 31, so it is negative for a negative value.
   * `new NetDecimal("-1.50").getBits()` is `[150, 0, 0, -2147352576]`.
   */
  getBits(): [number, number, number, number] {
    const b = this.bits;
    const word = (shift: bigint): number => Number(BigInt.asIntN(32, b >> shift));
    const flags = (b >> 96n) & 0xffn;
    const negative = ((b >> 104n) & 1n) === 1n;
    return [word(0n), word(32n), word(64n), Number(BigInt.asIntN(32, (flags << 16n) | (negative ? 1n << 31n : 0n)))];
  }

  /**
   * `new decimal(int[])`: the inverse of `getBits`, from four signed 32-bit integers. The scale is kept as given:
   * `NetDecimal.fromInts([150, 0, 0, 2 << 16])` is `1.50`. `RangeError` for flags that are not valid (a bit set other than the scale in
   * bits 16 to 23 and the sign in bit 31, or a scale above 28) or a length other than four; `TypeError` for anything but integers.
   * A negative zero loses its sign: this type has none.
   */
  static fromInts(ints: readonly number[]): NetDecimal {
    if (!Array.isArray(ints)) throw new TypeError("fromInts needs an array of four integers");
    if (ints.length !== 4) throw new RangeError("bits must hold four integers");
    const [lo, mid, hi, flags] = ints.map(int32);
    const f = flags! >>> 0;
    const scale = (f >>> 16) & 0xff;
    if ((f & 0x7f00ffff) !== 0 || scale > 28) throw new RangeError("Value was invalid.");
    return fromWords(lo!, mid!, hi!, f >>> 31 === 1, scale);
  }

  /**
   * `decimal.TryParse(text, styles, provider, out d)`: `null` where .NET returns false (not a number in those styles, or a value that does not fit).
   * By default `NumberStyles.Number` in the invariant culture: white space and one sign (before or after) around the digits, a point and group
   * separators (`" 1,234.50-"` is `-1234.50`); no exponent, currency or parentheses. The constructor is more lenient (it reads an exponent).
   * `TypeError` when `text` is not a string, `RangeError` for styles a decimal cannot use (.NET throws `ArgumentException`) or a culture that is not in the table.
   */
  static tryParse(text: string, options: ParseOptions = {}): NetDecimal | null {
    if (typeof text !== "string") throw new TypeError(`tryParse needs a string, not ${typeof text}`);
    const [styles, culture, dotnet] = parseSettings(options);
    const bits = run(() => native.tryParseStyles(text, styles, culture, dotnet));
    return bits == null ? null : wrap(bits);
  }

  /**
   * `decimal.Parse(text, styles, provider)`: like `tryParse`, but `FormatError` for a text that is not a number in those styles and `OverflowError`
   * for a value that does not fit in 96 bits.
   */
  static parse(text: string, options: ParseOptions = {}): NetDecimal {
    if (typeof text !== "string") throw new TypeError(`parse needs a string, not ${typeof text}`);
    const [styles, culture, dotnet] = parseSettings(options);
    return wrap(run(() => native.parseStyles(text, styles, culture, dotnet), text));
  }

  /**
   * `new decimal(lo, mid, hi, isNegative, scale)`: the magnitude as three signed 32-bit integers (`-1` is `0xFFFFFFFF`), the sign and the
   * scale. `RangeError` when `scale` is not from 0 to 28. A zero never keeps a sign here, so `fromParts(0, 0, 0, true, 2)` is `0.00`.
   */
  static fromParts(lo: number, mid: number, hi: number, isNegative: boolean, scale: number): NetDecimal {
    const words = [lo, mid, hi].map(int32);
    if (typeof isNegative !== "boolean") throw new TypeError("isNegative must be a boolean");
    if (!Number.isInteger(scale)) throw new TypeError("scale must be an integer");
    if (scale < 0 || scale > 28) throw new RangeError("Scale must be between 0 and 28.");
    return fromWords(words[0]!, words[1]!, words[2]!, isNegative, scale);
  }

  /** Number of digits after the decimal point (0 to 28). */
  get scale(): number {
    const m = this.#small();
    return m !== -1 ? this.#s : Number((this.bits >> 96n) & 0xffn);
  }

  isZero(): boolean {
    const m = this.#small();
    if (m <= -3) return false;
    return m >= 0 ? m === 0 : (this.bits & MAGNITUDE) === 0n;
  }

  /** `Math.Sign`: -1, 0 or 1. */
  sign(): -1 | 0 | 1 {
    const m = this.#small();
    if (m >= 0) return m === 0 ? 0 : this.#n ? -1 : 1;
    if (m <= -3) return this.#n ? -1 : 1;
    return native.sign(this.bits) as -1 | 0 | 1;
  }

  /** `decimal.IsInteger`: no fractional part (`1.00` is an integer). */
  isInteger(): boolean {
    return native.test(this.bits, 0);
  }

  /** `decimal.IsNegative`: below zero. A zero has no sign here, where .NET says `true` for its `-0m`. */
  isNegative(): boolean {
    const m = this.#small();
    return m !== -1 ? this.#n : native.test(this.bits, 1);
  }

  /** `decimal.IsPositive`: zero or above (`true` for zero, as .NET). */
  isPositive(): boolean {
    const m = this.#small();
    return m !== -1 ? !this.#n : native.test(this.bits, 2);
  }

  /** `decimal.IsEvenInteger`: an integer divisible by 2; zero is even. */
  isEvenInteger(): boolean {
    return native.test(this.bits, 3);
  }

  /** `decimal.IsOddInteger`: an integer that is not divisible by 2. */
  isOddInteger(): boolean {
    return native.test(this.bits, 4);
  }

  /** `decimal.IsCanonical`: `true` at scale 0 and when the last digit is not 0 (`1.0` and `0.00` are not canonical). */
  isCanonical(): boolean {
    return native.test(this.bits, 5);
  }

  /** `Math.Min`: the smaller value (`b` when they are equal, so `min(1.0, 1.00)` is `1.00`). */
  static min(a: Operand, b: Operand): NetDecimal {
    return wrap(run(() => native.pick(0, bitsOf(a), bitsOf(b))));
  }

  /** `Math.Max`: the larger value (`a` when they are equal). */
  static max(a: Operand, b: Operand): NetDecimal {
    return wrap(run(() => native.pick(1, bitsOf(a), bitsOf(b))));
  }

  /** `decimal.MinMagnitude`: the value closer to zero. */
  static minMagnitude(a: Operand, b: Operand): NetDecimal {
    return wrap(run(() => native.pick(2, bitsOf(a), bitsOf(b))));
  }

  /** `decimal.MaxMagnitude`: the value farther from zero. */
  static maxMagnitude(a: Operand, b: Operand): NetDecimal {
    return wrap(run(() => native.pick(3, bitsOf(a), bitsOf(b))));
  }

  /** `Math.Clamp`: this value limited to `low..high`; `RangeError` when `low` is above `high`. */
  clamp(low: Operand, high: Operand): NetDecimal {
    const [l, h] = [bitsOf(low), bitsOf(high)];
    return wrap(run(() => native.clamp(this.bits, l, h)));
  }

  /** `decimal.CopySign`: this magnitude with the sign of `sign` (a zero counts as positive). */
  copySign(sign: Operand): NetDecimal {
    const s = bitsOf(sign);
    return wrap(run(() => native.pick(4, this.bits, s)));
  }

  /** `this + other`; the scale is the larger of the two. */
  add(other: Operand): NetDecimal {
    const b = other instanceof NetDecimal ? other : new NetDecimal(other);
    return this.#addSub(b, false) ?? wrap(run(() => native.add(this.bits, b.bits)));
  }

  sub(other: Operand): NetDecimal {
    const b = other instanceof NetDecimal ? other : new NetDecimal(other);
    return this.#addSub(b, true) ?? wrap(run(() => native.sub(this.bits, b.bits)));
  }

  /** The sum or difference when both magnitudes (after alignment) are below 2**53, otherwise `null` (the native module does it). */
  #addSub(o: NetDecimal, subtract: boolean): NetDecimal | null {
    const am = this.#small();
    const bm = o.#small();
    if (am < 0 || bm < 0) return null;
    const sa = this.#s;
    const sb = o.#s;
    let x = am;
    let y = bm;
    let scale = sa;
    if (sa < sb) {
      x = am * P10[sb - sa]!;
      scale = sb;
    } else if (sb < sa) y = bm * P10[sa - sb]!;
    if (x > SAFE || y > SAFE) return null;
    const r = (this.#n ? -x : x) + (o.#n !== subtract ? -y : y);
    if (r > SAFE || r < -SAFE) return null;
    return make(Math.abs(r), scale, r < 0);
  }

  /** `this * other`; the scales add up, capped at 28 (half to even). */
  mul(other: Operand): NetDecimal {
    const b = other instanceof NetDecimal ? other : new NetDecimal(other);
    const am = this.#small();
    const bm = b.#small();
    if (am >= 0 && bm >= 0) {
      const p = am * bm;
      const s = this.#s + b.#s;
      if (s <= 28 && p !== 0) {
        if (p <= SAFE) return make(p, s, this.#n !== b.#n);
        // The exact product needs up to 106 bits: keep the factors, it is only worked out if something asks for it.
        if (p < BELOW_2_96) return makeProduct(am, bm, s, this.#n !== b.#n);
      }
    }
    return wrap(run(() => native.mul(this.bits, b.bits)));
  }

  /** `this / other` to 28 digits, trailing zeros removed as .NET does. */
  div(other: Operand): NetDecimal {
    const b = other instanceof NetDecimal ? other : new NetDecimal(other);
    const am = this.#small();
    const bm = b.#small();
    if (am >= 0 && bm > 0) {
      const sa = this.#s;
      const sb = b.#s;
      if (am === 0) return make(0, sa > sb ? sa - sb : 0, false);
      const quotient = divide(am, sa, bm, sb, this.#n !== b.#n);
      if (quotient !== null) return quotient;
    }
    return wrap(run(() => native.div(this.bits, b.bits)));
  }

  /** Remainder with the sign of `this`. */
  rem(other: Operand): NetDecimal {
    const b = other instanceof NetDecimal ? other : new NetDecimal(other);
    return wrap(run(() => native.rem(this.bits, b.bits)));
  }

  neg(): NetDecimal {
    const m = this.#small();
    if (m >= 0) return make(m, this.#s, !this.#n && m !== 0);
    return wrap(run(() => native.negate(this.bits)));
  }

  abs(): NetDecimal {
    const m = this.#small();
    if (m >= 0) return this.#n ? make(m, this.#s, false) : this;
    return (this.bits & SIGN) === 0n ? this : this.neg();
  }

  /** -1, 0 or 1 by value (the scale is ignored). */
  compareTo(other: Operand): number {
    return this.#compare(other instanceof NetDecimal ? other : new NetDecimal(other));
  }

  #compare(o: NetDecimal): number {
    const am = this.#small();
    const bm = o.#small();
    if (am >= 0 && bm >= 0) {
      const na = am !== 0 && this.#n;
      const nb = bm !== 0 && o.#n;
      if (am === 0 || bm === 0 || na !== nb) {
        // a zero, or opposite signs: no alignment needed
        const a = am === 0 ? 0 : na ? -1 : 1;
        const b = bm === 0 ? 0 : nb ? -1 : 1;
        return a < b ? -1 : a > b ? 1 : 0;
      }
      const sa = this.#s;
      const sb = o.#s;
      const x = sa < sb ? am * P10[sb - sa]! : am;
      const y = sb < sa ? bm * P10[sa - sb]! : bm;
      if (x <= SAFE && y <= SAFE) {
        const c = x < y ? -1 : x > y ? 1 : 0;
        return na ? -c : c;
      }
    }
    return run(() => native.compare(this.bits, o.bits));
  }

  /** Equality by value; `false` for anything that cannot be a decimal. */
  equals(other: unknown): boolean {
    let b: NetDecimal;
    try {
      b = other instanceof NetDecimal ? other : new NetDecimal(other as Operand);
    } catch {
      return false;
    }
    return this.#compare(b) === 0;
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
    if (!(decimals >= 0 && decimals <= 28 && decimals === Math.floor(decimals))) throw new RangeError("decimals must be between 0 and 28");
    const code = mode === "even" ? 0 : (ROUNDING_CODES[mode] ?? 0);
    const m = this.#small();
    if (m === -3) {
      const k = this.#s - decimals;
      if (k <= 0) return this;
      if (k <= 15) {
        const r = roundProduct(this.#a, this.#b, P10[k]!, this.#n, code);
        if (r >= 0) return make(r, decimals, this.#n && r !== 0);
        return roundWide(this.#a, this.#b, P10[k]!, this.#n, code, decimals);
      }
    } else if (m >= 0) {
      const k = this.#s - decimals;
      if (k <= 0) return this;
      if (k <= 15) {
        const p = P10[k]!;
        const rest = m % p;
        let q = (m - rest) / p;
        const n = this.#n;
        // the discarded digits against one half (2 * rest and p are exact), then the mode
        const twice = rest * 2;
        let up: boolean;
        switch (code) {
          case 1: // AwayFromZero
            up = twice >= p;
            break;
          case 2: // ToZero
            up = false;
            break;
          case 3: // ToNegativeInfinity
            up = n && rest > 0;
            break;
          case 4: // ToPositiveInfinity
            up = !n && rest > 0;
            break;
          default: // ToEven
            up = twice > p || (twice === p && q % 2 === 1);
        }
        if (up) q += 1;
        return make(q, decimals, n && q !== 0);
      }
    }
    return wrap(run(() => native.round(this.bits, decimals, code)));
  }

  /** `Math.Truncate`. */
  truncate(): NetDecimal {
    return this.#integral(0);
  }

  /** `Math.Floor`. */
  floor(): NetDecimal {
    return this.#integral(1);
  }

  /** `Math.Ceiling`. */
  ceiling(): NetDecimal {
    return this.#integral(2);
  }

  #integral(mode: 0 | 1 | 2): NetDecimal {
    const m = this.#small();
    if (m >= 0) {
      const s = this.#s;
      if (s === 0) return this;
      if (s <= 15) {
        const p = P10[s]!;
        const rest = m % p;
        let q = (m - rest) / p;
        const n = this.#n;
        if (rest > 0 && (mode === 1 ? n : mode === 2 ? !n : false)) q += 1;
        return make(q, 0, n && q !== 0);
      }
    }
    return wrap(run(() => native.integral(this.bits, mode)));
  }

  #integer(bits: 8 | 16 | 32 | 64, signed: boolean, what: string): bigint {
    try {
      return run(() => native.toInteger(this.bits, bits, signed));
    } catch (error) {
      if (error instanceof OverflowError) throw new OverflowError(`Value was either too large or too small for ${what}.`);
      throw error;
    }
  }

  /** `decimal.ToByte`: the value truncated towards zero; `OverflowError` outside 0 to 255. */
  toByte(): number {
    return Number(this.#integer(8, false, "an unsigned byte"));
  }

  /** `decimal.ToSByte`: truncated towards zero; `OverflowError` outside -128 to 127. */
  toSByte(): number {
    return Number(this.#integer(8, true, "a signed byte"));
  }

  /** `decimal.ToInt16`: truncated towards zero; `OverflowError` outside the range of a 16-bit integer. */
  toInt16(): number {
    return Number(this.#integer(16, true, "an Int16"));
  }

  /** `decimal.ToUInt16`: truncated towards zero; `OverflowError` outside 0 to 65535. */
  toUInt16(): number {
    return Number(this.#integer(16, false, "a UInt16"));
  }

  /** `decimal.ToInt32`: truncated towards zero; `OverflowError` outside the range of a 32-bit integer. */
  toInt32(): number {
    return Number(this.#integer(32, true, "an Int32"));
  }

  /** `decimal.ToUInt32`: truncated towards zero; `OverflowError` outside 0 to 4294967295. */
  toUInt32(): number {
    return Number(this.#integer(32, false, "a UInt32"));
  }

  /** `decimal.ToInt64`: truncated towards zero, as a `bigint` (a `number` cannot hold 64 bits); `OverflowError` outside the range. */
  toInt64(): bigint {
    return this.#integer(64, true, "an Int64");
  }

  /** `decimal.ToUInt64`: truncated towards zero, as a `bigint`; `OverflowError` outside 0 to 2**64 - 1. */
  toUInt64(): bigint {
    return this.#integer(64, false, "a UInt64");
  }

  /**
   * `decimal.ToDouble`. Below `dotnet: 11` (default 9, which covers .NET Core 3.1 to 10) the value is
   * `(low 64 bits + high 32 bits * 2**64) / 10**scale` computed in double, as .NET does, so it is not always the nearest double;
   * from 11 on it is the nearest double.
   */
  toDouble(options: { dotnet?: number } = {}): number {
    return run(() => native.toDouble(this.bits, dotnetExact(options)));
  }

  /** `decimal.ToSingle`: `toDouble` narrowed to 32 bits, returned as the number it is. `dotnet` as for `toDouble`. */
  toSingle(options: { dotnet?: number } = {}): number {
    return run(() => native.toSingle(this.bits, dotnetExact(options)));
  }

  /**
   * Text in the invariant culture with all its decimals; or, with a `format`, `decimal.ToString(format, provider)`: a standard format (`"N2"`,
   * `"C"`, `"P1"`, `"E3"`, `"F0"`, `"G"`, `"R"`) or a custom one (`"#,##0.00"`, `"0.0%"`, `"0.###E+00"`), written with the symbols of
   * `options.culture` (a culture of the table, the invariant culture by default).
   *
   * `options.dotnet` is the major .NET version to imitate: before 7 `"R"` is refused for a decimal, before 6 a precision has at most two digits
   * (`"F100"` is then a custom format); 7 and later, 9 by default, agree.
   *
   * `FormatError` for a format .NET refuses (`"D"`, `"X"`), `RangeError` for a precision above 1,000,000 digits or a culture that is not in the table.
   */
  toString(format?: string, options: { culture?: string; dotnet?: number } = {}): string {
    if (format === undefined) {
      const m = this.#small();
      if (m < 0) return run(() => native.format(this.bits));
      const s = this.#s;
      let digits = String(m);
      if (s > 0) {
        if (digits.length <= s) digits = "0".repeat(s + 1 - digits.length) + digits;
        digits = `${digits.slice(0, digits.length - s)}.${digits.slice(digits.length - s)}`;
      }
      return this.#n ? `-${digits}` : digits;
    }
    if (typeof format !== "string") throw new TypeError("format must be a string");
    const { culture = "", dotnet = 9 } = options;
    if (typeof culture !== "string") throw new TypeError("culture must be a string");
    if (!Number.isInteger(dotnet) || dotnet < 1) throw new RangeError("dotnet is a major version number (4 for .NET Framework, 6, 8, 9, 10...)");
    return run(() => native.formatWith(this.bits, format, culture, dotnet));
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

export const ZERO = new NetDecimal(0);
export const ONE = new NetDecimal(1);
export const MINUS_ONE = new NetDecimal(-1);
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
