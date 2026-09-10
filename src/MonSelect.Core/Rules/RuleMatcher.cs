using System.Text.RegularExpressions;
using MonSelect.Core.Windows;

namespace MonSelect.Core.Rules;

/// <summary>
/// Decide qué regla gobierna una ventana. Puro y sin estado: es la pieza que
/// más se testea porque es donde el usuario va a discutir el comportamiento.
/// </summary>
public static class RuleMatcher
{
    /// <summary>
    /// Primera regla habilitada que matchea, en el orden del archivo. No hay
    /// scoring por especificidad: con veinte reglas, un ganador impredecible es
    /// imposible de depurar.
    /// </summary>
    public static Rule? FirstMatch(IReadOnlyList<Rule> rules, WindowInfo window)
    {
        foreach (var rule in rules)
        {
            if (rule.Enabled && Matches(rule, window))
                return rule;
        }

        return null;
    }

    public static bool Matches(Rule rule, WindowInfo window)
    {
        var c = rule.Match;

        if (c.Exe is not null && !ExeMatches(c.Exe, window.ExePath))
            return false;

        if (c.CommandLine is not null && !TextMatches(c.CommandLine, window.CommandLine))
            return false;

        if (c.ClassName is not null
            && !string.Equals(c.ClassName, window.ClassName, StringComparison.Ordinal))
            return false;

        if (c.Title is not null && !RegexMatches(c.Title, window.Title))
            return false;

        if (c.Aumid is not null
            && !string.Equals(c.Aumid, window.Aumid, StringComparison.Ordinal))
            return false;

        return true;
    }

    /// <summary>
    /// Igualdad de path por defecto, normalizando separadores y sin distinguir
    /// mayúsculas; regex si el patrón viene envuelto entre barras, igual que
    /// <see cref="TextMatches"/>.
    /// </summary>
    /// <remarks>
    /// El regex existe por las aplicaciones que se actualizan solas: Discord
    /// vive en <c>AppData\Local\Discord\app-1.0.9256\Discord.exe</c> y Claude
    /// Desktop en <c>WindowsApps\Claude_1.49585.0.0_x64__...</c>, con lo que un
    /// path exacto deja de existir en el próximo update y la regla muere en
    /// silencio. Con <c>exe: /\\Discord\\app-[\d.]+\\Discord\.exe$/</c> la
    /// regla sobrevive.
    ///
    /// El regex se evalúa contra el path tal como lo reporta Windows, o sea con
    /// barras invertidas y sin normalizar: el patrón lo escribe una persona y
    /// tiene que poder anclar lo que ve en <c>--diagnose</c>. Se ignoran
    /// mayúsculas, como en la comparación literal.
    /// </remarks>
    private static bool ExeMatches(string pattern, string? actual)
    {
        if (actual is null)
            return false;

        if (AsRegex(pattern) is { } regex)
            return RegexMatches(regex, actual, ignoreCase: true);

        return string.Equals(Normalise(pattern), Normalise(actual), StringComparison.OrdinalIgnoreCase);

        static string Normalise(string path) => path.Replace('/', '\\').TrimEnd('\\');
    }

    /// <summary>Substring por defecto; regex si el patrón viene envuelto entre barras.</summary>
    private static bool TextMatches(string pattern, string? actual)
    {
        if (actual is null)
            return false;

        if (AsRegex(pattern) is { } regex)
            return RegexMatches(regex, actual);

        return actual.Contains(pattern, StringComparison.OrdinalIgnoreCase);
    }

    /// <summary>
    /// El contenido del patrón si viene envuelto entre barras, o null si es
    /// texto literal. "//" no cuenta: un regex vacío matchearía cualquier
    /// ventana del escritorio, y es mucho más probable que sea un dedazo que un
    /// "cualquier programa" escrito a propósito.
    /// </summary>
    private static string? AsRegex(string pattern)
        => pattern.Length > 2 && pattern[0] == '/' && pattern[^1] == '/'
            ? pattern[1..^1]
            : null;

    /// <summary>
    /// Un regex inválido no matchea en vez de tirar excepción: la config la
    /// escribe una persona a mano y no puede tumbar el servicio.
    /// </summary>
    private static bool RegexMatches(string pattern, string? actual, bool ignoreCase = false)
    {
        if (actual is null)
            return false;

        var options = ignoreCase
            ? RegexOptions.CultureInvariant | RegexOptions.IgnoreCase
            : RegexOptions.CultureInvariant;

        try
        {
            return Regex.IsMatch(actual, pattern, options, TimeSpan.FromMilliseconds(100));
        }
        catch (ArgumentException)
        {
            return false;
        }
        catch (RegexMatchTimeoutException)
        {
            return false;
        }
    }
}
