using MonSelect.Core.Monitors;
using MonSelect.Core.Win32;
using MonSelect.Core.Windows;

namespace MonSelect.Core.Rules;

/// <param name="RuleName">La regla cuyo rect se convirtió.</param>
/// <param name="OldRect">El rect en coordenadas del escritorio.</param>
/// <param name="NewRect">El mismo lugar, relativo al origen de su monitor.</param>
public sealed record RectMigration(string RuleName, Rect OldRect, Rect NewRect);

/// <param name="Applied">Si el archivo se reescribió.</param>
/// <param name="Rects">Los rect convertidos, para loguearlos.</param>
public sealed record RectSpaceMigrationResult(bool Applied, IReadOnlyList<RectMigration> Rects)
{
    public static readonly RectSpaceMigrationResult Nothing =
        new(false, Array.Empty<RectMigration>());
}

/// <summary>
/// Sube rules.yaml de <c>version: 1</c> a
/// <c>version: <see cref="RuleSet.MonitorRelativeRectVersion"/></c>, pasando los
/// rect de coordenadas del escritorio a coordenadas del monitor de cada regla.
/// </summary>
/// <remarks>
/// El rect de una regla describe un lugar DENTRO del monitor que la regla
/// nombra, pero la version 1 lo guardaba en coordenadas del escritorio virtual,
/// que Windows reacomoda solo: el 2026-09-10 un cambio de driver corrió el panel
/// vertical del dueño 4px y sus tres reglas quedaron con una franja de
/// escritorio a la vista, todas con el monitor correctamente resuelto. Ver
/// <see cref="RectSpace"/>.
///
/// La conversión es una identidad para la disposición de monitores del momento
/// en que corre: ninguna ventana se mueve por migrar. Eso también quiere decir
/// que hay que migrar con los monitores en su lugar — si el panel está
/// desconectado, se espera.
/// </remarks>
public static class RectSpaceMigration
{
    /// <summary>
    /// Migra el archivo si se puede. No se puede cuando alguna regla con rect
    /// apunta a un monitor que no está conectado: sin su origen no hay con qué
    /// convertir, y adivinar con otro monitor dejaría la ventana en el lugar
    /// equivocado cuando ese panel vuelva. En ese caso no se toca nada y el
    /// archivo sigue en version 1, que funciona igual; se vuelve a intentar en
    /// el próximo reload.
    /// </summary>
    public static RectSpaceMigrationResult Migrate(string rulesPath, IMonitorSystem monitors)
    {
        if (!File.Exists(rulesPath))
            return RectSpaceMigrationResult.Nothing;

        var registry = new MonitorRegistry(monitors);
        var result = RectSpaceMigrationResult.Nothing;

        YamlStore.Update(rulesPath, set =>
        {
            result = Plan(set, registry);
            return result.Applied ? Apply(set, result.Rects) : set;
        });

        return result;
    }

    private static RectSpaceMigrationResult Plan(RuleSet set, MonitorRegistry registry)
    {
        if (set.Version >= RuleSet.MonitorRelativeRectVersion)
            return RectSpaceMigrationResult.Nothing;

        var rects = new List<RectMigration>();

        foreach (var rule in set.Rules)
        {
            if (rule.Place.Rect is not { } rect)
                continue;

            var origin = OriginOf(rule, set, registry);
            if (origin is null)
                return RectSpaceMigrationResult.Nothing;

            rects.Add(new RectMigration(rule.Name, rect, Translate(rect, -origin.Value.X, -origin.Value.Y)));
        }

        return new RectSpaceMigrationResult(true, rects);
    }

    /// <summary>
    /// Origen del monitor al que apunta la regla, o null si no se puede saber.
    /// Se usa el primer alias: una regla <c>rotate</c> con rect explícito
    /// tendría un rect por monitor, que el formato no soporta, así que el rect
    /// pertenece al primero igual que al aplicar.
    /// </summary>
    private static (int X, int Y)? OriginOf(Rule rule, RuleSet set, MonitorRegistry registry)
    {
        var aliases = rule.Place.MonitorAliases;
        if (aliases.Count == 0 || !set.Monitors.TryGetValue(aliases[0], out var declared))
            return null;

        // Skip a propósito: sin el monitor de la regla no hay conversión posible,
        // y el fallback de la política sirve para colocar una ventana, no para
        // reescribir el archivo del usuario.
        var monitor = registry.Resolve(new MonitorId(declared.Path), IfMissing.Skip, default);
        return monitor is null ? null : (monitor.Bounds.Left, monitor.Bounds.Top);
    }

    private static Rect Translate(Rect rect, int dx, int dy)
        => Rect.FromLtrb(rect.Left + dx, rect.Top + dy, rect.Right + dx, rect.Bottom + dy);

    private static RuleSet Apply(RuleSet set, IReadOnlyList<RectMigration> rects)
    {
        var byName = rects.ToDictionary(r => r.RuleName, StringComparer.Ordinal);

        var rules = set.Rules
            .Select(rule => byName.TryGetValue(rule.Name, out var migration)
                ? rule with { Place = rule.Place with { Rect = migration.NewRect } }
                : rule)
            .ToList();

        return set with { Version = RuleSet.MonitorRelativeRectVersion, Rules = rules };
    }
}
