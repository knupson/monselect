using System.Text.RegularExpressions;
using MonSelect.Core.Monitors;

namespace MonSelect.Core.Rules;

/// <summary>Qué campo del bloque monitors: se puso al día.</summary>
public enum MonitorHealField
{
    /// <summary>El monitorDevicePath, que Windows reescribe al cambiar el driver de video.</summary>
    Path,

    /// <summary>El label generado, que lleva el \\.\DISPLAYn y Windows lo reasigna.</summary>
    Label,
}

/// <param name="Alias">El alias del bloque monitors: que se tocó.</param>
/// <param name="Field">Qué campo.</param>
/// <param name="OldValue">Lo que había guardado, ya desfasado.</param>
/// <param name="NewValue">Lo que corresponde hoy.</param>
public sealed record MonitorHeal(
    string Alias, MonitorHealField Field, string OldValue, string NewValue);

/// <summary>
/// Pone al día el bloque <c>monitors:</c> de rules.yaml cuando Windows cambió
/// de opinión sobre cómo se llaman las cosas: el <c>path</c> cuando empezó a
/// enumerar los mismos paneles con otra device-instance de adaptador (pasa al
/// reinstalar el driver de video o cambiar la GPU), y el <c>label</c> cuando
/// reasignó los <c>\\.\DISPLAYn</c> con los que se generó.
/// </summary>
/// <remarks>
/// <see cref="MonitorRegistry"/> ya resuelve esos monitores por panel + UID, así
/// que las reglas funcionan sin esto. El healer existe para que el archivo deje
/// de mentir: mientras el path guardado sea el viejo, cada resolución entra por
/// el escalón tolerante, la pestaña Reglas muestra un path que no le corresponde
/// a ningún monitor conectado, y una segunda instalación de driver acumularía un
/// desfasaje que ya nadie puede leer a mano.
///
/// Sólo se tocan <c>path</c> y <c>label</c>, y sólo cuando el panel está
/// conectado y su clave estable es inequívoca. Los alias, las reglas y
/// cualquier label escrito a mano quedan como estaban.
/// </remarks>
public static class MonitorPathHealer
{
    /// <summary>
    /// Un label tal como lo genera <see cref="ConfigSeed"/>: "DISPLAY4
    /// 1920x1080", con "(principal)" opcional. Sirve para distinguir un label
    /// generado, que se puede regenerar sin perder nada, de uno que escribió
    /// una persona, que no se toca nunca.
    /// </summary>
    private static readonly Regex GeneratedLabel = new(
        @"^DISPLAY\d+ \d+x\d+( \(principal\))?$",
        RegexOptions.CultureInvariant | RegexOptions.IgnoreCase);

    /// <summary>
    /// Cura el bloque monitors: de <paramref name="rulesPath"/> y devuelve lo
    /// que cambió, para que el llamador lo loguee. Lista vacía = el archivo no
    /// se tocó.
    /// </summary>
    /// <remarks>
    /// Escribir rules.yaml dispara el FileSystemWatcher de la app, o sea un
    /// reload extra. Es idempotente: en esa segunda pasada todo matchea, el
    /// plan sale vacío y no hay escritura, así que el rebote muere en una vuelta.
    /// </remarks>
    public static IReadOnlyList<MonitorHeal> Heal(string rulesPath, IMonitorSystem monitors)
    {
        if (!File.Exists(rulesPath))
            return Array.Empty<MonitorHeal>();

        var registry = new MonitorRegistry(monitors);
        IReadOnlyList<MonitorHeal> heals = Array.Empty<MonitorHeal>();

        // El plan se calcula adentro de Update, contra el RuleSet que hay en el
        // disco en ese instante y bajo el mutex del archivo: si otra ventana de
        // Reglas agregó algo entre la carga y esto, se cura sobre lo nuevo.
        YamlStore.Update(rulesPath, set =>
        {
            heals = Plan(set, registry);
            return heals.Count == 0 ? set : WithHealedMonitors(set, heals);
        });

        return heals;
    }

    /// <summary>
    /// Qué hay para curar. Un alias que no resuelve por ninguna vía (el monitor
    /// se fue, el path es ilegible, la clave está empatada entre dos paneles) no
    /// se toca: no hay nada que se sepa cierto con lo que reemplazarlo.
    /// </summary>
    private static List<MonitorHeal> Plan(RuleSet set, MonitorRegistry registry)
    {
        var heals = new List<MonitorHeal>();

        foreach (var (alias, declared) in set.Monitors)
        {
            var resolution = registry.ResolveDetailed(
                new MonitorId(declared.Path), IfMissing.Skip, default);

            if (resolution.Monitor is not { } monitor)
                continue;

            if (resolution.Match == MonitorMatch.StableKey)
            {
                heals.Add(new MonitorHeal(
                    alias, MonitorHealField.Path, declared.Path, monitor.Id.DevicePath));
            }

            // Un label puede quedar viejo sin que el path cambie: reconectar un
            // monitor a otro puerto renumera los DISPLAYn y nada más.
            var label = ConfigSeed.Label(monitor);
            if (GeneratedLabel.IsMatch(declared.Label)
                && !string.Equals(declared.Label, label, StringComparison.Ordinal))
            {
                heals.Add(new MonitorHeal(alias, MonitorHealField.Label, declared.Label, label));
            }
        }

        return heals;
    }

    private static RuleSet WithHealedMonitors(RuleSet set, IReadOnlyList<MonitorHeal> heals)
    {
        var monitors = new Dictionary<string, MonitorAlias>(set.Monitors, StringComparer.Ordinal);

        foreach (var heal in heals)
        {
            monitors[heal.Alias] = heal.Field switch
            {
                MonitorHealField.Path => monitors[heal.Alias] with { Path = heal.NewValue },
                MonitorHealField.Label => monitors[heal.Alias] with { Label = heal.NewValue },
                _ => monitors[heal.Alias],
            };
        }

        return set with { Monitors = monitors };
    }
}
