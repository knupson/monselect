using MonSelect.Core.Monitors;
using MonSelect.Core.Windows;

namespace MonSelect.Core.Rules;

public sealed record MonitorAlias(string Path, string Label);

public sealed record RuleSet(
    int Version,
    IReadOnlyDictionary<string, MonitorAlias> Monitors,
    IReadOnlyList<Rule> Rules)
{
    /// <summary>
    /// Primera versión con los rects relativos al monitor de la regla. Hasta la
    /// 1 inclusive estaban en coordenadas del escritorio, que se rompen cuando
    /// Windows reacomoda el origen de un panel.
    /// </summary>
    public const int MonitorRelativeRectVersion = 2;

    /// <summary>
    /// En qué coordenadas hay que leer los <c>rect</c> de estas reglas. Vive
    /// acá y no en el motor para que haya un solo lugar que ate versión de
    /// archivo con semántica de rect. Ver <see cref="RectSpace"/>.
    /// </summary>
    public RectSpace RectSpace => Version >= MonitorRelativeRectVersion
        ? RectSpace.Monitor
        : RectSpace.Desktop;

    public static readonly RuleSet Empty = new(
        1,
        new Dictionary<string, MonitorAlias>(),
        Array.Empty<Rule>());

    /// <summary>
    /// Alias declarado en el bloque monitors: para este monitor, o null si el
    /// monitor no tiene alias en la config actual. Lo usa la GUI para mostrar y
    /// para armar una regla nueva a partir de una ventana ya colocada a mano.
    /// </summary>
    public string? AliasFor(MonitorId id)
    {
        foreach (var (alias, monitor) in Monitors)
        {
            if (string.Equals(monitor.Path, id.DevicePath, StringComparison.OrdinalIgnoreCase))
                return alias;
        }

        return null;
    }
}

/// <summary>Config ilegible. El mensaje va directo al tray, así que tiene que ser humano.</summary>
public sealed class RuleSetFormatException(string message, Exception? inner = null)
    : Exception(message, inner);
