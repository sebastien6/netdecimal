using System.Globalization;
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
        decimal a = f[1].Length > 0 ? decimal.Parse(f[1], NumberStyles.Float, inv) : 0m;
        decimal b = f[2].Length > 0 ? decimal.Parse(f[2], NumberStyles.Float, inv) : 0m;
        int dp = f[3].Length > 0 ? int.Parse(f[3]) : 0;
        var mode = f[4] == "away" ? MidpointRounding.AwayFromZero : MidpointRounding.ToEven;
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
    catch (OverflowException) { r = "ERR:overflow"; if (line.StartsWith("fromd|")) { Console.WriteLine(r); continue; } }
    catch (DivideByZeroException) { r = "ERR:div0"; }
    catch (FormatException) { r = "ERR:format"; }
    catch (ArgumentOutOfRangeException) { r = "ERR:range"; }
    Console.WriteLine(r);
}
