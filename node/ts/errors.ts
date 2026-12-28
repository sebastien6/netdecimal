/** A result or a value that does not fit in a .NET decimal (`System.OverflowException`). */
export class OverflowError extends RangeError {
  override name = "OverflowError";
}

/** Division or remainder by zero (`System.DivideByZeroException`). */
export class DivideByZeroError extends RangeError {
  override name = "DivideByZeroError";
}

/** Text that is not a number (`System.FormatException`). */
export class FormatError extends SyntaxError {
  override name = "FormatError";
}

/** Turns an error of the native module (its message starts with a code) into the matching class. */
export function translate(error: unknown, text?: string): unknown {
  if (!(error instanceof Error) || !error.message.startsWith("ND_")) return error;
  const [code, ...rest] = error.message.split(" ");
  switch (code) {
    case "ND_OVERFLOW":
      return new OverflowError("Value was either too large or too small for a Decimal.");
    case "ND_DIVIDE_BY_ZERO":
      return new DivideByZeroError("Attempted to divide by zero.");
    case "ND_RANGE":
      return new RangeError("the lower bound is greater than the upper bound");
    case "ND_STYLES":
      return new RangeError("styles must be NumberStyles flags a decimal can use (not AllowHexSpecifier, no other bit)");
    case "ND_CULTURE":
      return new RangeError('unknown culture: "" (invariant), en-US, en-GB, fr-FR, de-DE, es-ES, it-IT, pt-BR or ja-JP');
    case "ND_BAD_FORMAT":
      return new FormatError("the format string is not one .NET accepts");
    case "ND_PRECISION":
      return new RangeError("the precision of a format is at most 1,000,000 digits");
    case "ND_DEPTH":
      return new RangeError("structure too deep, or circular reference");
    case "ND_REFUSED":
      return new RangeError(rest.join(" "));
    case "ND_JSON":
      return new SyntaxError(rest.join(" "));
    default:
      return new FormatError(text === undefined ? "not a valid decimal" : `not a valid decimal: ${JSON.stringify(text)}`);
  }
}
