// Writer oracle for System.Text.Json. Reads one line per case: [option set, tagged tree] (the trees of tools/wire_oracle/gen.py) and writes, per line,
// "OK:" and the base64 of what JsonSerializer.Serialize returns for the object graph, or "ERR:" and the type of the exception (messages differ between
// versions and are not part of the contract). The object graph is what an application builds: Dictionary<string, object>, List<object>, long, BigInteger,
// double, decimal, string, DateTime, DateTimeOffset, bool, null.
//
// Option sets: default, relaxed (JavaScriptEncoder.UnsafeRelaxedJsonEscaping), string (JsonNumberHandling.WriteAsString), relaxed+string.
// JsonNumberHandling exists since .NET 5: on 3.1 the "string" sets answer "ERR:Unsupported". It is reached by reflection so that one build runs everywhere.
using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Numerics;
using System.Reflection;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;

internal static class Program
{
    private static readonly Dictionary<string, JsonSerializerOptions> Sets = new Dictionary<string, JsonSerializerOptions>();

    private static JsonSerializerOptions Make(bool relaxed, bool asString)
    {
        var o = new JsonSerializerOptions();
        if (relaxed) o.Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping;
        if (asString)
        {
            var p = typeof(JsonSerializerOptions).GetProperty("NumberHandling");
            if (p == null) return null;
            p.SetValue(o, Enum.ToObject(p.PropertyType, 1)); // JsonNumberHandling.WriteAsString
        }
        return o;
    }

    private static void Main()
    {
        Sets["default"] = Make(false, false);
        Sets["relaxed"] = Make(true, false);
        Sets["string"] = Make(false, true);
        Sets["relaxed+string"] = Make(true, true);
        var stdout = new StreamWriter(Console.OpenStandardOutput(), new UTF8Encoding(false), 1 << 16) { NewLine = "\n" };
        string line;
        while ((line = Console.In.ReadLine()) != null)
        {
            string answer;
            try
            {
                using (var doc = JsonDocument.Parse(line))
                {
                    var root = doc.RootElement;
                    var options = Sets[root[0].GetString()];
                    if (options == null) answer = "ERR:Unsupported";
                    else
                    {
                        var text = JsonSerializer.Serialize(Build(root[1]), typeof(object), options);
                        answer = "OK:" + Convert.ToBase64String(Encoding.UTF8.GetBytes(text));
                    }
                }
            }
            catch (Exception e)
            {
                answer = "ERR:" + e.GetType().Name;
            }
            stdout.WriteLine(answer);
        }
        stdout.Flush();
    }

    private static string Utf16(JsonElement units)
    {
        var sb = new StringBuilder();
        foreach (var u in units.EnumerateArray()) sb.Append((char)u.GetInt32());
        return sb.ToString();
    }

    private static object Build(JsonElement t)
    {
        switch (t[0].GetString())
        {
            case "n": return null;
            case "b": return t[1].GetBoolean();
            case "i":
                var i = BigInteger.Parse(t[1].GetString(), CultureInfo.InvariantCulture);
                return i >= long.MinValue && i <= long.MaxValue ? (object)(long)i : i;
            case "f": return BitConverter.Int64BitsToDouble(unchecked((long)Convert.ToUInt64(t[1].GetString(), 16)));
            case "d": return decimal.Parse(t[1].GetString(), NumberStyles.Number, CultureInfo.InvariantCulture);
            case "s": return Utf16(t[1]);
            case "day": return new DateTime(t[1].GetInt32(), t[2].GetInt32(), t[3].GetInt32());
            case "t": // year, month, day, hour, minute, second, ticks, offset in minutes or null
                var when = new DateTime(t[1].GetInt32(), t[2].GetInt32(), t[3].GetInt32(), t[4].GetInt32(), t[5].GetInt32(), t[6].GetInt32()).AddTicks(t[7].GetInt64());
                if (t[8].ValueKind == JsonValueKind.Null) return when;
                var offset = t[8].GetInt32();
                if (offset == 0) return DateTime.SpecifyKind(when, DateTimeKind.Utc);
                return new DateTimeOffset(when, TimeSpan.FromMinutes(offset));
            case "a": return t[1].EnumerateArray().Select(Build).ToList();
            case "o":
                var map = new Dictionary<string, object>();
                foreach (var pair in t[1].EnumerateArray()) map[Utf16(pair[0])] = Build(pair[1]);
                return map;
            default: throw new ArgumentException("unknown tag");
        }
    }
}
