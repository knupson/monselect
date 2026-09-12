using System.Runtime.InteropServices;

namespace MonSelect.Core.Win32;

/// <summary>Rectángulo en coordenadas de pantalla, layout compatible con RECT de Win32.</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly record struct Rect(int Left, int Top, int Right, int Bottom)
{
    public int Width => Right - Left;
    public int Height => Bottom - Top;
    public bool IsEmpty => Width <= 0 || Height <= 0;

    public static Rect FromLtrb(int left, int top, int right, int bottom)
        => new(left, top, right, bottom);

    public override string ToString() => $"({Left},{Top})-({Right},{Bottom}) {Width}x{Height}";
}

[StructLayout(LayoutKind.Sequential)]
public readonly record struct Point(int X, int Y);

[Flags]
public enum WindowStyles : uint
{
    Popup = 0x80000000,
    Child = 0x40000000,
    Minimize = 0x20000000,
    Visible = 0x10000000,
    ClipSiblings = 0x04000000,
    Maximize = 0x01000000,
    Caption = 0x00C00000,
    Border = 0x00800000,
    DlgFrame = 0x00400000,
    SysMenu = 0x00080000,
    ThickFrame = 0x00040000,
    MinimizeBox = 0x00020000,
    MaximizeBox = 0x00010000,
}

/// <summary>Los extended styles que deciden si una ventana es de aplicación o auxiliar.</summary>
[Flags]
public enum WindowExStyles : uint
{
    /// <summary>Paleta/auxiliar: Windows la excluye del alt-tab y de la barra de tareas.</summary>
    ToolWindow = 0x00000080,

    /// <summary>
    /// Fuerza el status de ventana de aplicación aunque tenga dueño. Existe
    /// justamente para que una ventana propietaria pueda declarar "soy una
    /// ventana principal"; respetarlo es lo que evita que el filtro se coma
    /// una ventana legítima.
    /// </summary>
    AppWindow = 0x00040000,
}

public enum ShowCommand
{
    Hide = 0,
    Normal = 1,
    Minimized = 2,
    Maximized = 3,
    Restore = 9,
}

[Flags]
public enum SetWindowPosFlags : uint
{
    NoSize = 0x0001,
    NoMove = 0x0002,
    NoZOrder = 0x0004,
    NoActivate = 0x0010,
    FrameChanged = 0x0020,
}

public static class GwlIndex
{
    public const int Style = -16;
    public const int ExStyle = -20;
}

/// <summary>
/// Operaciones sobre el style de una ventana. Se aísla acá para poder testearla
/// sin ventanas reales: es la parte del borderless que más fácil se rompe.
/// </summary>
public static class StyleMath
{
    private const uint BorderBits = (uint)(WindowStyles.Caption | WindowStyles.ThickFrame);

    /// <summary>Quita caption y thickframe, dejando el resto del style intacto.</summary>
    public static uint StripBorders(uint style) => style & ~BorderBits;

    /// <summary>True si la ventana no tiene ni caption ni thickframe.</summary>
    public static bool IsBorderless(uint style) => (style & BorderBits) == 0;

    /// <summary>
    /// True si la ventana está maximizada ahora mismo. Minimizada gana: Windows
    /// conserva WS_MAXIMIZE prendido en una ventana que se minimizó estando
    /// maximizada, para saber a qué estado volver.
    /// </summary>
    public static bool IsMaximized(uint style)
        => (style & (uint)WindowStyles.Maximize) != 0
           && (style & (uint)WindowStyles.Minimize) == 0;

    /// <summary>
    /// True si la ventana es de las que una persona acomoda en un monitor, y
    /// no un auxiliar que su framework creó para sus propios fines.
    ///
    /// Hace falta porque las reglas matchean por <c>exe</c> + <c>class</c>, y
    /// esas dos cosas NO distinguen la ventana principal de las auxiliares:
    /// <c>Chrome_WidgetWin_1</c> es la clase de todo widget top-level de
    /// Chromium/Electron —incluido el menú del icono de bandeja— y
    /// <c>SunAwtFrame</c> la de todo <c>java.awt.Frame</c>. Sin este filtro,
    /// una regla escrita para la ventana principal le pega a todas.
    ///
    /// Los tres criterios son necesarios y ninguno alcanza solo, medido contra
    /// el escritorio real:
    ///
    ///  - <paramref name="visible"/> es el único que atrapa a las que su app
    ///    nunca mostró: el <c>Chrome_WidgetWin_1</c> sin título de Claude
    ///    Desktop no tiene dueño, no es toolwindow y sí tiene <c>WS_CAPTION</c>,
    ///    así que los otros dos la dejan pasar entera. Y es la que más duele:
    ///    colocarla con <c>state: maximized</c> la HACE visible.
    ///  - <paramref name="hasOwner"/> y ToolWindow son los únicos que atrapan a
    ///    las que sí se muestran — menús, popups y paletas. El filtro de
    ///    visibilidad no las toca, porque mientras están en pantalla son
    ///    visibles de verdad.
    ///  - <c>WS_POPUP</c> sin <c>WS_CAPTION</c> atrapa al menú de bandeja que
    ///    su aplicación construyó como ventana propia en vez de pedirle el menú
    ///    a Windows: el de JDownloader es un <c>java.awt.Frame</c>, o sea la
    ///    misma clase <c>SunAwtFrame</c> que su ventana principal, sin dueño,
    ///    sin toolwindow y visible de verdad mientras está en pantalla. Los
    ///    otros criterios lo dejan pasar entero.
    ///
    /// A eso se suma <c>WS_CHILD</c>, que se rechaza siempre: una ventana hija
    /// vive en coordenadas de su padre y colocarla no significa nada.
    ///
    /// <c>WS_EX_APPWINDOW</c> gana sobre dueño y ToolWindow — existe para que
    /// una ventana con dueño pueda declararse principal, y respetarlo es lo que
    /// evita comerse una ventana legítima — pero NO sobre visible ni sobre
    /// <c>WS_CHILD</c>, que no son negociables.
    /// </summary>
    public static bool IsApplicationWindow(bool visible, bool hasOwner, uint style, uint exStyle)
    {
        if (!visible)
            return false;

        // Una ventana hija no se coloca: vive en coordenadas de su padre y
        // SetWindowPlacement contra ella no significa nada. El hook entrega
        // eventos de hijas igual que de top-level, y no tienen dueño ni son
        // toolwindow, así que los otros criterios las dejan pasar enteras.
        // Medido: Chrome_RenderWidgetHostHWND ("Chrome Legacy Window") e
        // "Intermediate D3D Window" aparecen así decenas de veces por minuto —
        // esta última es la que se persiguió como supuesto bug de composición
        // de Chromium mientras se investigaba todo esto.
        if ((style & (uint)WindowStyles.Child) != 0)
            return false;

        if ((exStyle & (uint)WindowExStyles.AppWindow) != 0)
            return true;

        // Un WS_POPUP sin barra de título no es algo que una persona acomode:
        // no tiene por dónde agarrarlo ni botón de maximizar que pulsar. Así se
        // construyen los menús y paneles que una aplicación dibuja por su
        // cuenta en vez de pedirle el menú a Windows — el del icono de bandeja
        // de JDownloader, medido el 2026-09-12, es un java.awt.Frame de la
        // misma clase SunAwtFrame que su ventana principal, así que la regla
        // escrita para ésta lo maximizaba a pantalla completa.
        //
        // Las dos condiciones juntas, y no cada una por su lado: exigir caption
        // a secas descartaría los juegos en borderless (Diablo Immortal,
        // 0x15000000, sin caption y sin WS_POPUP), y descartar todo WS_POPUP se
        // comería el marco de las apps de Store, que es WS_POPUP con caption.
        if (IsPopupWithoutTitleBar(style))
            return false;

        if ((exStyle & (uint)WindowExStyles.ToolWindow) != 0)
            return false;

        return !hasOwner;
    }

    /// <summary>
    /// True si la ventana es un <c>WS_POPUP</c> al que le falta la barra de
    /// título. Ojo al usarlo fuera de la clasificación: <c>state: borderless</c>
    /// deja a una ventana principal con esta misma pinta, y por eso el probe
    /// clasifica con el style ORIGINAL de las que nosotros desmarcamos —
    /// ver <c>WindowProbe</c>.
    /// </summary>
    private static bool IsPopupWithoutTitleBar(uint style)
        => (style & (uint)WindowStyles.Popup) != 0
           && (style & (uint)WindowStyles.Caption) != (uint)WindowStyles.Caption;
}
