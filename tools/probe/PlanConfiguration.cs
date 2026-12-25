using MonSelect.Core.Monitors;
using MonSelect.Core.Rules;
using MonSelect.Core.Win32;

public static class PlanConfiguration
{
    // Equivalente en memoria a HealMonitorPaths + MigrateRectSpace de Bootstrap.
    // Se cura antes de migrar y se difiere TODA la migración si falta un origen.
    public static RuleSet Prepare(RuleSet set, MonitorRegistry registry)
    {
        // Bootstrap vuelve a cargar el YAML después de curar: el loader usa OrdinalIgnoreCase.
        var aliases = new Dictionary<string, MonitorAlias>(set.Monitors, StringComparer.OrdinalIgnoreCase);
        foreach (var (alias, declared) in set.Monitors)
        {
            var resolution = registry.ResolveDetailed(new MonitorId(declared.Path), IfMissing.Skip, default);
            if (resolution.Match == MonitorMatch.StableKey)
                aliases[alias] = declared with { Path = resolution.Monitor!.Id.DevicePath };
        }
        set = set with { Monitors = aliases };
        if (set.Version >= RuleSet.MonitorRelativeRectVersion) return set;
        var rects = new Dictionary<string, Rect>(StringComparer.Ordinal);
        var duplicate = false;
        foreach (var rule in set.Rules)
        {
            if (rule.Place.Rect is not { } rect) continue;
            var alias = rule.Place.MonitorAliases.FirstOrDefault();
            if (alias is null || !set.Monitors.TryGetValue(alias, out var declared)) return set;
            var monitor = registry.Resolve(new MonitorId(declared.Path), IfMissing.Skip, default);
            if (monitor is null) return set;
            // ToDictionary de la migración de la app falla ante nombres con rect duplicados.
            if (!rects.TryAdd(rule.Name, Rect.FromLtrb(rect.Left - monitor.Bounds.Left,
                rect.Top - monitor.Bounds.Top, rect.Right - monitor.Bounds.Left, rect.Bottom - monitor.Bounds.Top)))
                duplicate = true;
        }
        if (duplicate) throw new ArgumentException("No se pueden migrar reglas con rect y nombre duplicado");
        return set with
        {
            Version = RuleSet.MonitorRelativeRectVersion,
            Rules = set.Rules.Select(r => rects.TryGetValue(r.Name, out var rect)
                ? r with { Place = r.Place with { Rect = rect } } : r).ToList()
        };
    }
}
