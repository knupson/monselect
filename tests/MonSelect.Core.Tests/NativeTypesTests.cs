using MonSelect.Core.Win32;

namespace MonSelect.Core.Tests;

public class NativeTypesTests
{
    [Fact]
    public void Rect_computes_width_and_height()
    {
        var r = Rect.FromLtrb(3000, 0, 4920, 1080);
        Assert.Equal(1920, r.Width);
        Assert.Equal(1080, r.Height);
        Assert.False(r.IsEmpty);
    }

    [Fact]
    public void Rect_with_zero_area_is_empty()
    {
        Assert.True(Rect.FromLtrb(10, 10, 10, 400).IsEmpty);
        Assert.True(Rect.FromLtrb(10, 10, 400, 10).IsEmpty);
    }

    // El style medido en la ventana de RustDesk en el spec, seccion 3.3.
    private const uint RustDeskBorderless = 0x150B0000;

    [Fact]
    public void Recognises_the_measured_borderless_style()
    {
        Assert.True(StyleMath.IsBorderless(RustDeskBorderless));
    }

    [Fact]
    public void A_normal_overlapped_window_is_not_borderless()
    {
        uint overlapped = (uint)(WindowStyles.Visible
            | WindowStyles.Caption
            | WindowStyles.ThickFrame);
        Assert.False(StyleMath.IsBorderless(overlapped));
    }

    [Fact]
    public void Stripping_borders_produces_a_borderless_style_and_keeps_the_rest()
    {
        uint overlapped = (uint)(WindowStyles.Visible
            | WindowStyles.Caption
            | WindowStyles.ThickFrame);

        uint stripped = StyleMath.StripBorders(overlapped);

        Assert.True(StyleMath.IsBorderless(stripped));
        Assert.Equal((uint)WindowStyles.Visible, stripped & (uint)WindowStyles.Visible);
    }

    [Fact]
    public void Stripping_borders_twice_changes_nothing_further()
    {
        uint once = StyleMath.StripBorders(0x00CF0000);
        Assert.Equal(once, StyleMath.StripBorders(once));
    }

    [Fact]
    public void An_invisible_window_is_never_an_application_window()
    {
        // El auxiliar que su framework creo y nunca mostro. Medido contra Claude
        // Desktop: sin dueno, sin toolwindow, CON WS_CAPTION. Es el unico de los
        // tres criterios que lo atrapa, y el que mas importa: colocarlo con
        // state: maximized lo HACE visible.
        Assert.False(StyleMath.IsApplicationWindow(visible: false, hasOwner: false, style: 0, exStyle: 0));
    }

    [Fact]
    public void A_visible_owned_window_is_not_an_application_window()
    {
        // Menus, dialogos y popups tienen dueno. Mientras estan en pantalla son
        // visibles de verdad, asi que el filtro de visibilidad no los toca: este
        // es el unico criterio que los frena.
        Assert.False(StyleMath.IsApplicationWindow(visible: true, hasOwner: true, style: 0, exStyle: 0));
    }

    [Fact]
    public void A_visible_toolwindow_is_not_an_application_window()
    {
        Assert.False(StyleMath.IsApplicationWindow(
            visible: true, hasOwner: false, style: 0, exStyle: (uint)WindowExStyles.ToolWindow));
    }

    [Fact]
    public void WS_EX_APPWINDOW_wins_over_owner_and_toolwindow()
    {
        // El estilo existe para que una ventana con dueno pueda declararse
        // principal. Respetarlo es lo que evita que el filtro se coma una
        // ventana legitima que solo es rara por dentro.
        Assert.True(StyleMath.IsApplicationWindow(
            visible: true,
            hasOwner: true,
            style: 0,
            exStyle: (uint)(WindowExStyles.AppWindow | WindowExStyles.ToolWindow)));
    }

    [Fact]
    public void But_WS_EX_APPWINDOW_cannot_resurrect_a_window_that_is_not_visible()
    {
        // La visibilidad no es negociable ni con APPWINDOW: MonSelect mueve
        // ventanas, no las muestra.
        Assert.False(StyleMath.IsApplicationWindow(
            visible: false, hasOwner: false, style: 0, exStyle: (uint)WindowExStyles.AppWindow));
    }

    [Fact]
    public void A_plain_visible_top_level_window_is_an_application_window()
    {
        Assert.True(StyleMath.IsApplicationWindow(visible: true, hasOwner: false, style: 0, exStyle: 0));
    }

    [Fact]
    public void A_child_window_is_never_an_application_window()
    {
        // Chrome_RenderWidgetHostHWND e "Intermediate D3D Window": visibles, sin
        // dueno, sin toolwindow — los otros criterios las dejan pasar enteras.
        // Colocar una hija no significa nada: vive en coordenadas de su padre.
        Assert.False(StyleMath.IsApplicationWindow(
            visible: true, hasOwner: false, style: (uint)WindowStyles.Child, exStyle: 0));
    }

    [Fact]
    public void Not_even_WS_EX_APPWINDOW_rescues_a_child_window()
    {
        Assert.False(StyleMath.IsApplicationWindow(
            visible: true,
            hasOwner: false,
            style: (uint)WindowStyles.Child,
            exStyle: (uint)WindowExStyles.AppWindow));
    }

    [Fact]
    public void A_popup_without_a_title_bar_is_not_an_application_window()
    {
        // El menu del icono de bandeja de JDownloader, medido el 2026-09-12 con
        // --watch-windows: nace oculto y 4 ms despues se muestra junto al cursor,
        // 326x417. Es un java.awt.Frame de verdad, asi que la clase es
        // SunAwtFrame igual que la ventana principal; y no tiene dueno, no es
        // toolwindow, no es hija y es visible de verdad mientras esta en
        // pantalla. Ninguno de los otros criterios lo toca: sin este, la regla
        // escrita para la ventana principal lo maximizaba a pantalla completa.
        Assert.False(StyleMath.IsApplicationWindow(
            visible: true, hasOwner: false, style: 0x960B0000, exStyle: 0));
    }

    [Fact]
    public void A_popup_that_does_have_a_title_bar_is_an_application_window()
    {
        // ApplicationFrameWindow (el marco de las apps de Store) es WS_POPUP y
        // tiene barra de titulo: es una ventana principal como cualquier otra.
        // Lo que descalifica a un popup es no tener por donde agarrarlo.
        Assert.True(StyleMath.IsApplicationWindow(
            visible: true, hasOwner: false, style: 0x95CF0000, exStyle: 0));
    }

    [Fact]
    public void A_window_without_a_title_bar_that_is_not_a_popup_stays_an_application_window()
    {
        // Diablo Immortal en borderless: 0x15000000, sin caption y sin
        // thickframe, pero sin WS_POPUP. Es una ventana principal y hay que
        // poder colocarla. El criterio es la conjuncion de las dos cosas —
        // exigir caption a secas se comeria todos los juegos.
        Assert.True(StyleMath.IsApplicationWindow(
            visible: true, hasOwner: false, style: 0x15000000, exStyle: 0));
    }

    [Fact]
    public void WS_EX_APPWINDOW_wins_over_a_popup_without_a_title_bar()
    {
        // Misma regla que con dueno y toolwindow: una ventana que se declara
        // principal se respeta. Visible y WS_CHILD siguen sin ser negociables.
        Assert.True(StyleMath.IsApplicationWindow(
            visible: true,
            hasOwner: false,
            style: 0x960B0000,
            exStyle: (uint)WindowExStyles.AppWindow));
    }
}
