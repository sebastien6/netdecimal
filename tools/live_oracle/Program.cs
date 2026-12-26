using System.Linq;
﻿using System.Globalization;
// Lab only. Reads lines "op|a|b|dp|mode" from stdin, prints one result per line computed with System.Decimal.
var inv = CultureInfo.InvariantCulture;
string line;
while ((line = Console.ReadLine()) != null)
{
    var f = line.Split('|');
    string r;
    try
    {
        if (f[0] == "fromd")
        {
            // the cast (decimal)double of the runtime this oracle runs on: a is the 16 hex digits of the double
            double x = BitConverter.Int64BitsToDouble(Convert.ToInt64(f[1], 16));
            var parts = decimal.GetBits((decimal)x);
            Console.WriteLine(((decimal)x).ToString(inv) + "|" + ((parts[3] >> 16) & 0xFF));
            continue;
        }
        if (f[0] == "froms")
        {
            // the cast (decimal)float of the runtime this oracle runs on: a is the 8 hex digits of the float
            float x = BitConverter.Int32BitsToSingle(Convert.ToInt32(f[1], 16));
            var parts = decimal.GetBits((decimal)x);
            Console.WriteLine(((decimal)x).ToString(inv) + "|" + ((parts[3] >> 16) & 0xFF));
            continue;
        }
        if (f[0] == "conv")
        {
            // "conv|kind|decimal": the explicit conversions out of a decimal. Integers print as text, floating point as the hex of its bits.
            decimal d = decimal.Parse(f[2], NumberStyles.Float, inv);
            Console.WriteLine(f[1] switch
            {
                "byte" => decimal.ToByte(d).ToString(inv),
                "sbyte" => decimal.ToSByte(d).ToString(inv),
                "i16" => decimal.ToInt16(d).ToString(inv),
                "u16" => decimal.ToUInt16(d).ToString(inv),
                "i32" => decimal.ToInt32(d).ToString(inv),
                "u32" => decimal.ToUInt32(d).ToString(inv),
                "i64" => decimal.ToInt64(d).ToString(inv),
                "u64" => decimal.ToUInt64(d).ToString(inv),
                "f64" => BitConverter.DoubleToInt64Bits(decimal.ToDouble(d)).ToString("x16"),
                "f32" => BitConverter.SingleToInt32Bits(decimal.ToSingle(d)).ToString("x8"),
                "cvt32" => Convert.ToInt32(d).ToString(inv), // Convert rounds to even, the cast truncates
                _ => throw new InvalidOperationException("kind"),
            });
            continue;
        }
        if (f[0] is "bits" or "frombits" or "fromparts")
        {
            // "bits|d": GetBits. "frombits|lo|mid|hi|flags": new decimal(int[]). "fromparts|lo|mid|hi|neg|scale": new decimal(lo, mid, hi, isNegative, scale).
            // All print the four ints of GetBits of the result, so the scale and the sign of a zero are compared too.
            decimal d = f[0] switch
            {
                "bits" => decimal.Parse(f[1], NumberStyles.Float, inv),
                "frombits" => new decimal(new[] { int.Parse(f[1], inv), int.Parse(f[2], inv), int.Parse(f[3], inv), int.Parse(f[4], inv) }),
                _ => new decimal(int.Parse(f[1], inv), int.Parse(f[2], inv), int.Parse(f[3], inv), f[4] == "1", byte.Parse(f[5], inv)),
            };
            Console.WriteLine(string.Join("|", decimal.GetBits(d)));
            continue;
        }
        if (f[0] == "tryparse")
        {
            // "tryparse|hex": decimal.TryParse(text, NumberStyles.Number, invariant). The text travels as the hex of its UTF-8 bytes, so spaces, "|",
            // control characters and non-ASCII digits are safe. Prints "false", or the four ints of GetBits of the value (scale and sign included).
            var raw = new byte[f[1].Length / 2];
            for (int i = 0; i < raw.Length; i++) raw[i] = Convert.ToByte(f[1].Substring(2 * i, 2), 16);
            Console.WriteLine(decimal.TryParse(System.Text.Encoding.UTF8.GetString(raw), NumberStyles.Number, inv, out var parsed) ? string.Join("|", decimal.GetBits(parsed)) : "false");
            continue;
        }
        if (f[0] == "parsex")
        {
            // "parsex|hex|styles|culture": decimal.Parse(text, (NumberStyles)styles, CultureInfo.GetCultureInfo(culture)). The text is the hex of its
            // UTF-8 bytes, the culture "" is the invariant culture. Prints the four ints of GetBits, or ERR:Format, ERR:Overflow, ERR:Argument
            // (styles .NET refuses) or ERR:Culture. TryParse is checked to agree with Parse (false exactly when Parse throws).
            var rawx = new byte[f[1].Length / 2];
            for (int i = 0; i < rawx.Length; i++) rawx[i] = Convert.ToByte(f[1].Substring(2 * i, 2), 16);
            var textx = System.Text.Encoding.UTF8.GetString(rawx);
            var stylesx = (NumberStyles)int.Parse(f[2], inv);
            CultureInfo ci;
            try { ci = CultureInfo.GetCultureInfo(f[3]); }
            catch (CultureNotFoundException) { Console.WriteLine("ERR:Culture"); continue; }
            string res;
            try { res = string.Join("|", decimal.GetBits(decimal.Parse(textx, stylesx, ci))); }
            catch (FormatException) { res = "ERR:Format"; }
            catch (OverflowException) { res = "ERR:Overflow"; }
            catch (ArgumentException) { res = "ERR:Argument"; }
            if (!res.StartsWith("ERR:Argument"))
            {
                bool ok = decimal.TryParse(textx, stylesx, ci, out _);
                if (ok != !res.StartsWith("ERR")) res = "ERR:TryParseDisagrees";
            }
            Console.WriteLine(res);
            continue;
        }
        if (f[0] == "fmt")
        {
            // "fmt|decimal text|hex of the UTF-8 format|culture": decimal.ToString(format, culture). Prints the hex of the UTF-8 result, or
            // ERR:Format (FormatException), ERR:Culture.
            var rawf = new byte[f[2].Length / 2];
            for (int i = 0; i < rawf.Length; i++) rawf[i] = Convert.ToByte(f[2].Substring(2 * i, 2), 16);
            CultureInfo cf;
            try { cf = CultureInfo.GetCultureInfo(f[3]); }
            catch (CultureNotFoundException) { Console.WriteLine("ERR:Culture"); continue; }
            try { Console.WriteLine(BitConverter.ToString(System.Text.Encoding.UTF8.GetBytes(decimal.Parse(f[1], NumberStyles.Float, inv).ToString(System.Text.Encoding.UTF8.GetString(rawf), cf))).Replace("-", "").ToLowerInvariant()); }
            catch (FormatException) { Console.WriteLine("ERR:Format"); }
            continue;
        }
        if (f[0] == "nfi")
        {
            // "nfi|culture": every field of NumberFormatInfo that the formatting of a decimal reads, as name=value pairs (strings as \u hex escapes).
            var n = CultureInfo.GetCultureInfo(f[1]).NumberFormat;
            string Esc(string t) => string.Concat(t.Select(ch => ch < 127 && ch > 32 && ch != '\\' ? ch.ToString() : $"\\u{(int)ch:X4}"));
            string Sz(int[] a) => string.Join(",", a);
            Console.WriteLine(string.Join("|", new[]
            {
                $"cs={Esc(n.CurrencySymbol)}", $"cd={n.CurrencyDecimalDigits}", $"cds={Esc(n.CurrencyDecimalSeparator)}", $"cgs={Esc(n.CurrencyGroupSeparator)}",
                $"cgz={Sz(n.CurrencyGroupSizes)}", $"cpp={n.CurrencyPositivePattern}", $"cnp={n.CurrencyNegativePattern}",
                $"nd={n.NumberDecimalDigits}", $"nds={Esc(n.NumberDecimalSeparator)}", $"ngs={Esc(n.NumberGroupSeparator)}", $"ngz={Sz(n.NumberGroupSizes)}", $"nnp={n.NumberNegativePattern}",
                $"pd={n.PercentDecimalDigits}", $"pds={Esc(n.PercentDecimalSeparator)}", $"pgs={Esc(n.PercentGroupSeparator)}", $"pgz={Sz(n.PercentGroupSizes)}",
                $"ppp={n.PercentPositivePattern}", $"pnp={n.PercentNegativePattern}", $"ps={Esc(n.PercentSymbol)}", $"pm={Esc(n.PerMilleSymbol)}",
                $"neg={Esc(n.NegativeSign)}", $"pos={Esc(n.PositiveSign)}",
            }));
            continue;
        }
        if (f[0] == "mem")
        {
            // "mem|name|a|b|c": a static member of System.Decimal (or Math, for the ones every runtime has) found by reflection, so one build runs
            // on every runtime and a member that a runtime does not have prints ERR:missing. Decimals print as text, bool as true/false.
            var margs = new List<object>();
            for (int i = 2; i < f.Length && f[i].Length > 0; i++) margs.Add(decimal.Parse(f[i], NumberStyles.Float, inv));
            var types = margs.Select(_ => typeof(decimal)).ToArray();
            var m = (f[1] is "Min" or "Max" or "Clamp" or "Sign" ? typeof(Math) : typeof(decimal)).GetMethod(f[1], types);
            if (m == null) { Console.WriteLine("ERR:missing"); continue; }
            object? o;
            try { o = m.Invoke(null, margs.ToArray()); }
            catch (System.Reflection.TargetInvocationException e) when (e.InnerException != null) { throw e.InnerException; }
            Console.WriteLine(o switch { decimal x => x.ToString(inv), bool tf => tf ? "true" : "false", _ => Convert.ToString(o, inv) });
            continue;
        }
        decimal a = f[1].Length > 0 ? decimal.Parse(f[1], NumberStyles.Float, inv) : 0m;
        decimal b = f[2].Length > 0 ? decimal.Parse(f[2], NumberStyles.Float, inv) : 0m;
        int dp = f[3].Length > 0 ? int.Parse(f[3]) : 0;
        var mode = f[4] switch
        {
            "away" => MidpointRounding.AwayFromZero,
            "zero" => MidpointRounding.ToZero,
            "down" => MidpointRounding.ToNegativeInfinity,
            "up" => MidpointRounding.ToPositiveInfinity,
            _ => MidpointRounding.ToEven,
        };
        decimal v = f[0] switch
        {
            "parse" => a,
            "add" => a + b,
            "sub" => a - b,
            "mul" => a * b,
            "div" => a / b,
            "rem" => a % b,
            "round" => Math.Round(a, dp, mode),
            "trunc" => Math.Truncate(a),
            "floor" => Math.Floor(a),
            "ceil" => Math.Ceiling(a),
            _ => throw new InvalidOperationException("op"),
        };
        r = v.ToString(inv);
    }
    catch (OverflowException) { r = "ERR:overflow"; if (line.StartsWith("fromd|") || line.StartsWith("conv|") || line.StartsWith("mem|")) { Console.WriteLine(r); continue; } }
    catch (DivideByZeroException) { r = "ERR:div0"; }
    catch (FormatException) { r = "ERR:format"; }
    catch (ArgumentOutOfRangeException) { r = "ERR:range"; }
    catch (ArgumentException) { r = "ERR:arg"; }
    Console.WriteLine(r);
}
