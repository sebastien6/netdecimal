// Reads one tagged tree per line (JSON, see gen.py) and writes, per line, the base64 of what JsonConvert.SerializeObject returns
// with its default settings. Used to compare netdecimal.wire (Python) and the TypeScript package with the real Newtonsoft.Json.
using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Numerics;
using System.Text;
using Newtonsoft.Json;
using Newtonsoft.Json.Linq;

internal static class Program
{
    private static void Main()
    {
        var read = new JsonSerializerSettings { DateParseHandling = DateParseHandling.None };
        string line;
        while ((line = Console.In.ReadLine()) != null)
        {
            var node = JsonConvert.DeserializeObject<JArray>(line, read);
            var text = JsonConvert.SerializeObject(Build(node));
            Console.Out.WriteLine(Convert.ToBase64String(Encoding.UTF8.GetBytes(text)));
        }
    }

    private static string Utf16(JToken units) => new string(units.Select(u => (char)(int)u).ToArray());

    private static object Build(JToken t)
    {
        switch ((string)t[0])
        {
            case "n": return null;
            case "b": return (bool)t[1];
            case "i":
                var i = BigInteger.Parse((string)t[1], CultureInfo.InvariantCulture);
                return i >= long.MinValue && i <= long.MaxValue ? (object)(long)i : i;
            case "f": return BitConverter.Int64BitsToDouble(unchecked((long)Convert.ToUInt64((string)t[1], 16)));
            case "d": return decimal.Parse((string)t[1], NumberStyles.Number, CultureInfo.InvariantCulture);
            case "s": return Utf16(t[1]);
            case "day": return new DateTime((int)t[1], (int)t[2], (int)t[3]);
            case "t": // year, month, day, hour, minute, second, ticks, offset in minutes or null
                var when = new DateTime((int)t[1], (int)t[2], (int)t[3], (int)t[4], (int)t[5], (int)t[6]).AddTicks((long)t[7]);
                if (t[8].Type == JTokenType.Null) return when;
                var offset = (int)t[8];
                if (offset == 0) return DateTime.SpecifyKind(when, DateTimeKind.Utc);
                return new DateTimeOffset(when, TimeSpan.FromMinutes(offset));
            case "a": return t[1].Select(Build).ToList();
            case "o":
                var map = new Dictionary<string, object>();
                foreach (var pair in t[1]) map[Utf16(pair[0])] = Build(pair[1]);
                return map;
            default: throw new ArgumentException("unknown tag");
        }
    }
}
