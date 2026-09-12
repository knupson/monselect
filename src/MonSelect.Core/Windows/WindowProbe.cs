using MonSelect.Core.Win32;

namespace MonSelect.Core.Windows;

/// <summary>Lo que el motor necesita saber de una ventana. Existe para poder stubbearlo.</summary>
public interface IWindowDescriber
{
    WindowInfo? Describe(nint handle);
    long StartTicksOf(uint pid);

    /// <summary>Ver <see cref="IWindowSystem.MeasureContentInset"/>.</summary>
    int MeasureContentInset(nint handle);
}

/// <summary>
/// Construye el <see cref="WindowInfo"/> de un hwnd. Cachea exe path y command
/// line por pid: no cambian mientras el proceso viva, y leer el PEB en cada
/// evento sería caro.
/// </summary>
/// <param name="styles">
/// Los styles originales de las ventanas a las que MonSelect les sacó el marco.
/// Opcional: sin esto la clasificación sigue andando, sólo que una ventana con
/// <c>state: borderless</c> que además sea <c>WS_POPUP</c> pasaría por auxiliar
/// —le falta el <c>WS_CAPTION</c> que le sacamos nosotros— y el motor dejaría
/// de administrar justo la ventana que está administrando.
/// </param>
public sealed class WindowProbe(IWindowSystem system, StyleStore? styles = null) : IWindowDescriber
{
    private readonly Dictionary<uint, (string? Exe, string? CommandLine, long StartTicks)> _byPid = new();

    public WindowInfo? Describe(nint handle)
    {
        if (!system.IsWindow(handle))
            return null;

        NativeMethods.GetWindowThreadProcessId(handle, out var pid);

        var (exe, commandLine, startTicks) = ProcessFacts(pid);
        var style = system.GetStyle(handle);
        var bounds = system.GetBounds(handle);
        var visible = system.IsVisible(handle);

        return new WindowInfo(
            handle,
            pid,
            exe,
            commandLine,
            ClassName(handle),
            Title(handle),
            Aumid: null, // F1 no lee AppUserModelID; se agrega con el soporte de apps de Store.
            bounds,
            CurrentState(style),
            visible,
            StyleMath.IsApplicationWindow(
                visible,
                system.HasOwner(handle),
                StyleAsCreated(handle, pid, startTicks, style),
                system.GetExStyle(handle)));
    }

    /// <summary>
    /// El style que la aplicación le puso a su ventana, no el que quedó después
    /// de que nosotros la tocáramos. Sólo difiere en las ventanas a las que
    /// <c>state: borderless</c> les sacó caption y thickframe: clasificar por lo
    /// que vemos ahí haría que MonSelect dejara de reconocer como ventana de
    /// aplicación a una que él mismo está administrando.
    ///
    /// El registro tiene que ser de ESTA instancia del proceso. Windows recicla
    /// pids y handles, y un registro viejo rescataría a la ventana equivocada —
    /// el mismo motivo por el que el cache de exe y command line se valida
    /// contra el instante de arranque.
    /// </summary>
    private uint StyleAsCreated(nint handle, uint pid, long startTicks, uint current)
    {
        if (styles is null || !styles.TryGet(handle, out var record))
            return current;

        return record.ProcessId == pid && record.ProcessStartTicks == startTicks
            ? record.OriginalStyle
            : current;
    }

    public long StartTicksOf(uint pid) => ProcessFacts(pid).StartTicks;

    public int MeasureContentInset(nint handle) => system.MeasureContentInset(handle);

    private (string? Exe, string? CommandLine, long StartTicks) ProcessFacts(uint pid)
    {
        // El pid NO alcanza como clave. Windows los recicla, y un pid reciclado
        // con la entrada vieja adentro devuelve el exe y el command line del
        // proceso MUERTO: la regla matchea la aplicación equivocada, o deja de
        // matchear la correcta, sin error a la vista. El instante de arranque es
        // lo que distingue una instancia de otra — es para eso que
        // ProcessQuery.GetStartTicks existe.
        //
        // Antes esto se resolvía con un ForgetProcess(pid) que había que llamar
        // al morir el proceso, y que no llamaba nadie: el cache se envenenaba y
        // no había forma de notarlo. Validar contra el arranque no depende de
        // que alguien se acuerde de avisar.
        var startTicks = ProcessQuery.GetStartTicks(pid);

        if (_byPid.TryGetValue(pid, out var cached) && cached.StartTicks == startTicks)
            return cached;

        var facts = (
            ProcessQuery.GetExePath(pid),
            ProcessQuery.GetCommandLine(pid),
            startTicks);

        // Un fallo NO se cachea. Leer el PEB de un proceso que todavía se está
        // iniciando devuelve null, y guardarlo dejaría a esa instancia sin
        // command line para siempre: sus reglas no volverían a matchear nunca,
        // sin error visible. Se reintenta en el próximo evento de esa ventana.
        if (facts.Item1 is not null && facts.Item2 is not null)
            _byPid[pid] = facts;

        return facts;
    }

    private static WindowState CurrentState(uint style)
    {
        if ((style & (uint)WindowStyles.Minimize) != 0)
            return WindowState.Minimized;

        if ((style & (uint)WindowStyles.Maximize) != 0)
            return StyleMath.IsBorderless(style) ? WindowState.Borderless : WindowState.Maximized;

        return WindowState.Normal;
    }

    private static string ClassName(nint handle)
    {
        var buffer = new char[256];
        var length = NativeMethods.GetClassNameW(handle, buffer, buffer.Length);
        return length > 0 ? new string(buffer, 0, length) : string.Empty;
    }

    private static string Title(nint handle)
    {
        var length = NativeMethods.GetWindowTextLengthW(handle);
        if (length <= 0)
            return string.Empty;

        var buffer = new char[length + 1];
        var written = NativeMethods.GetWindowTextW(handle, buffer, buffer.Length);
        return written > 0 ? new string(buffer, 0, written) : string.Empty;
    }
}
