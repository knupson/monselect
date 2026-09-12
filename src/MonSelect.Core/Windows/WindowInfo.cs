using MonSelect.Core.Win32;

namespace MonSelect.Core.Windows;

/// <summary>
/// Snapshot inmutable de una ventana en el momento en que se la examinó.
/// Los campos nullables son los que pueden faltar por permisos: leer el command
/// line de un proceso elevado o de otro usuario falla, y eso no es un error.
/// </summary>
/// <param name="IsVisible"><c>IsWindowVisible</c> al momento de examinarla.</param>
/// <param name="IsApplicationWindow">
/// Si es de las ventanas que una persona acomoda, o un auxiliar de su
/// framework. Lo decide <c>StyleMath.IsApplicationWindow</c>, donde está
/// explicado por qué hacen falta los tres criterios y ninguno alcanza solo.
/// Los dos default <c>true</c> para que un WindowInfo construido a mano
/// (tests, captura desde la GUI) signifique "una ventana normal" sin decirlo.
/// </param>
public sealed record WindowInfo(
    nint Handle,
    uint ProcessId,
    string? ExePath,
    string? CommandLine,
    string ClassName,
    string Title,
    string? Aumid,
    Rect Bounds,
    WindowState CurrentState,
    bool IsVisible = true,
    bool IsApplicationWindow = true);
