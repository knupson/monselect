namespace MonSelect.Core.Monitors;

/// <summary>
/// Parte el monitorDevicePath en lo que identifica al panel y lo que sólo
/// identifica a la enumeración que hizo Windows esta vez.
/// </summary>
/// <remarks>
/// Un path se ve así:
/// <code>\\?\DISPLAY#RDG3150#7&amp;25cebdba&amp;0&amp;UID256#{e6f07b5f-...}</code>
/// <list type="bullet">
/// <item><c>RDG3150</c> — id de panel del EDID (fabricante + código de producto).</item>
/// <item><c>7&amp;25cebdba&amp;0</c> — device-instance del enumerador del adaptador.
/// NO es estable: reinstalar el driver de video, cambiar la GPU o re-enumerar
/// los puertos la cambia. El 2026-09-10 los cuatro monitores del dueño pasaron
/// de <c>7&amp;25cebdba&amp;0</c> a <c>7&amp;14843091&amp;0</c> de una sola vez, y como
/// <see cref="MonitorId"/> compara el path entero, el ruleset completo dejó de
/// resolver: cada regla logueó "el monitor no está conectado" con los cuatro
/// paneles enchufados y encendidos.</item>
/// <item><c>UID256</c> — la salida del adaptador a la que está conectado el panel.
/// Sobrevivió al cambio de driver y es lo que distingue dos monitores del mismo
/// modelo en puertos distintos.</item>
/// </list>
/// De ahí la clave estable: panel + UID. No se usa el serial del EDID porque en
/// este hardware aparece duplicado o en cero (spec, sección 3.2).
/// </remarks>
public static class MonitorPath
{
    /// <summary>
    /// Clave que identifica al panel independientemente de cómo lo enumeró
    /// Windows, o null si el path no tiene la forma esperada — un alias mal
    /// copiado a mano, un path truncado, o un formato futuro de Windows que no
    /// conocemos. Null significa "de este path sólo se puede confiar en la
    /// igualdad exacta": nunca se adivina.
    /// </summary>
    public static string? StableKeyOf(string? devicePath)
    {
        if (string.IsNullOrWhiteSpace(devicePath))
            return null;

        // [0] el prefijo \\?\DISPLAY, [1] el panel, [2] la instancia con el UID,
        // [3] el GUID de clase de dispositivo, que no aporta identidad.
        var segments = devicePath.Split('#');
        if (segments.Length < 3)
            return null;

        var panel = segments[1];
        if (string.IsNullOrWhiteSpace(panel))
            return null;

        var uid = Uid(segments[2]);
        if (uid is null)
            return null;

        return $"{panel.ToUpperInvariant()}#UID{uid}";
    }

    /// <summary>
    /// El número del token UID dentro del tramo de instancia, o null si no
    /// está. Se exige que sea numérico: un "UIDxyz" es un path que no
    /// entendemos, y tratarlo como identidad haría que dos monitores distintos
    /// con la misma basura se pisen entre sí.
    /// </summary>
    private static string? Uid(string instanceSegment)
    {
        foreach (var token in instanceSegment.Split('&'))
        {
            if (!token.StartsWith("UID", StringComparison.OrdinalIgnoreCase))
                continue;

            var digits = token[3..];
            if (digits.Length > 0 && digits.All(char.IsAsciiDigit))
                return digits;
        }

        return null;
    }
}
