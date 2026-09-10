using MonSelect.Core.Win32;

namespace MonSelect.Core.Monitors;

/// <summary>Qué hacer cuando el monitor que pide una regla no está conectado.</summary>
public enum IfMissing
{
    /// <summary>No aplicar la regla. Nunca colocar en un monitor equivocado.</summary>
    Skip,

    /// <summary>Caer al monitor principal.</summary>
    Primary,

    /// <summary>Caer al monitor más cercano a donde la ventana ya estaba.</summary>
    Nearest,
}

/// <summary>Por qué escalón entró la resolución de un monitor.</summary>
public enum MonitorMatch
{
    /// <summary>No se encontró el monitor y la política no dio reemplazo.</summary>
    None,

    /// <summary>El path guardado en la config es el path actual del monitor.</summary>
    Exact,

    /// <summary>
    /// El path guardado quedó viejo pero el panel está conectado: mismo id de
    /// panel y mismo UID, otra device-instance del adaptador. Ver <see cref="MonitorPath"/>.
    /// </summary>
    StableKey,

    /// <summary>El monitor no está y la política <see cref="IfMissing"/> eligió otro.</summary>
    Fallback,
}

/// <param name="Monitor">El monitor elegido, o null si no hubo ninguno.</param>
/// <param name="Match">Por qué escalón entró. Lo usan el log y el self-heal de la config.</param>
public sealed record MonitorResolution(MonitorInfo? Monitor, MonitorMatch Match);

public sealed class MonitorRegistry(IMonitorSystem system)
{
    public IReadOnlyList<MonitorInfo> Monitors => system.GetMonitors();

    public MonitorInfo? Primary()
        => system.GetMonitors().FirstOrDefault(m => m.IsPrimary);

    /// <param name="fallbackAnchor">
    /// Posición actual de la ventana, usada sólo por <see cref="IfMissing.Nearest"/>.
    /// </param>
    public MonitorInfo? Resolve(MonitorId id, IfMissing policy, Rect fallbackAnchor)
        => ResolveDetailed(id, policy, fallbackAnchor).Monitor;

    /// <summary>
    /// Como <see cref="Resolve"/>, pero además dice por qué escalón entró. Se
    /// resuelve en tres pasos, del más específico al más laxo:
    /// <list type="number">
    /// <item>path exacto — el caso normal;</item>
    /// <item>clave estable (panel + UID) — sobrevive a un cambio de driver de
    /// video, que reescribe la device-instance del adaptador dentro del path.
    /// Sólo se acepta si un único monitor conectado tiene esa clave: con dos
    /// candidatos no hay forma de saber cuál quiso el usuario, y adivinar
    /// mandaría la ventana al monitor equivocado;</item>
    /// <item>la política <see cref="IfMissing"/> del usuario.</item>
    /// </list>
    /// </summary>
    public MonitorResolution ResolveDetailed(MonitorId id, IfMissing policy, Rect fallbackAnchor)
    {
        var monitors = system.GetMonitors();

        var exact = monitors.FirstOrDefault(m => m.Id == id);
        if (exact is not null)
            return new MonitorResolution(exact, MonitorMatch.Exact);

        var byKey = ByStableKey(monitors, id);
        if (byKey is not null)
            return new MonitorResolution(byKey, MonitorMatch.StableKey);

        var fallback = policy switch
        {
            IfMissing.Skip => null,
            IfMissing.Primary => Primary(),
            IfMissing.Nearest => Nearest(monitors, fallbackAnchor),
            _ => null,
        };

        return fallback is null
            ? new MonitorResolution(null, MonitorMatch.None)
            : new MonitorResolution(fallback, MonitorMatch.Fallback);
    }

    /// <summary>
    /// El único monitor conectado cuya clave estable coincide con la del path
    /// pedido, o null si no hay ninguno, si hay más de uno, o si el path no
    /// tiene clave estable.
    /// </summary>
    private static MonitorInfo? ByStableKey(IReadOnlyList<MonitorInfo> monitors, MonitorId id)
    {
        var wanted = MonitorPath.StableKeyOf(id.DevicePath);
        if (wanted is null)
            return null;

        MonitorInfo? only = null;

        foreach (var monitor in monitors)
        {
            if (MonitorPath.StableKeyOf(monitor.Id.DevicePath) != wanted)
                continue;

            if (only is not null)
                return null;

            only = monitor;
        }

        return only;
    }

    private static MonitorInfo? Nearest(IReadOnlyList<MonitorInfo> monitors, Rect anchor)
    {
        if (monitors.Count == 0)
            return null;

        var ax = anchor.Left + anchor.Width / 2.0;
        var ay = anchor.Top + anchor.Height / 2.0;

        return monitors
            .OrderBy(m =>
            {
                var mx = m.Bounds.Left + m.Bounds.Width / 2.0;
                var my = m.Bounds.Top + m.Bounds.Height / 2.0;
                var dx = mx - ax;
                var dy = my - ay;
                return dx * dx + dy * dy;
            })
            .First();
    }
}
