// Lists the public members of System.Decimal and the Math and Convert overloads that take or return a decimal, as the running runtime has them.
using System;
using System.Linq;
using System.Reflection;

internal static class Program
{
    private static string Name(Type t) => t.IsGenericType
        ? t.Name.Split('`')[0] + "<" + string.Join(",", t.GetGenericArguments().Select(Name)) + ">"
        : t.IsByRef ? Name(t.GetElementType()) + "&" : t.Name;

    private static string Sig(MethodBase m)
    {
        var ps = string.Join(",", m.GetParameters().Select(p => Name(p.ParameterType)));
        var ret = m is MethodInfo mi ? Name(mi.ReturnType) : "void";
        return $"{m.DeclaringType.Name}.{m.Name}({ps}):{ret}";
    }

    private static bool Uses(MethodBase m) =>
        m.GetParameters().Any(p => p.ParameterType.Name.StartsWith("Decimal")) || (m is MethodInfo mi && mi.ReturnType == typeof(decimal));

    private static void Main()
    {
        var lines = new System.Collections.Generic.List<string>();
        foreach (var m in typeof(decimal).GetMembers(BindingFlags.Public | BindingFlags.Static | BindingFlags.Instance | BindingFlags.DeclaredOnly))
        {
            if (m is MethodBase mb) { if (!mb.Name.StartsWith("get_") && !mb.Name.StartsWith("set_")) lines.Add("Decimal\t" + Sig(mb)); }
            else lines.Add("Decimal\t" + m.MemberType + " " + m.Name);
        }
        foreach (var t in new[] { typeof(Math), typeof(Convert) })
            foreach (var m in t.GetMethods(BindingFlags.Public | BindingFlags.Static).Where(Uses)) lines.Add(t.Name + "\t" + Sig(m));
        foreach (var i in typeof(decimal).GetInterfaces()) lines.Add("Interface\t" + Name(i));
        foreach (var l in lines.Distinct().OrderBy(x => x, StringComparer.Ordinal)) Console.WriteLine(l);
    }
}
