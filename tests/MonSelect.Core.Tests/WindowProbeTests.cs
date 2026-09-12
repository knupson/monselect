using MonSelect.Core.Tests.Fakes;
using MonSelect.Core.Win32;
using MonSelect.Core.Windows;

namespace MonSelect.Core.Tests;

/// <summary>
/// El probe clasifica la ventana como la creó su aplicación, no como quedó
/// después de que MonSelect la tocó. Importa por una sola razón concreta:
/// <c>state: borderless</c> le saca WS_CAPTION, y el criterio que descarta los
/// popups sin barra de título tomaría por auxiliar a una ventana que es
/// principal y que encima estamos administrando nosotros.
/// </summary>
public class WindowProbeTests
{
    private const uint PopupWithCaption = 0x95CF0000;
    private const uint PopupAfterStrippingBorders = 0x95000000;

    [Fact]
    public void A_window_we_made_borderless_is_still_an_application_window()
    {
        var system = new FakeWindowSystem();
        system.Add(1, Rect.FromLtrb(0, 0, 800, 600), PopupAfterStrippingBorders);

        var styles = new StyleStore(Path.Combine(Path.GetTempPath(), "monselect-test-styles.json"));
        styles.Remember(new BorderlessRecord(
            Handle: 1,
            ProcessId: 0,
            ProcessStartTicks: 0,
            OriginalStyle: PopupWithCaption));

        var info = new WindowProbe(system, styles).Describe(1);

        Assert.NotNull(info);
        Assert.True(info!.IsApplicationWindow);
    }

    [Fact]
    public void Without_that_record_the_same_window_is_an_auxiliary()
    {
        // El otro lado del mismo test: sin el registro, el style que se ve es el
        // de un popup sin barra de título y el veredicto cambia. Si esto pasara
        // igual, el test de arriba estaría verificando nada.
        var system = new FakeWindowSystem();
        system.Add(1, Rect.FromLtrb(0, 0, 800, 600), PopupAfterStrippingBorders);

        var info = new WindowProbe(system).Describe(1);

        Assert.NotNull(info);
        Assert.False(info!.IsApplicationWindow);
    }

    [Fact]
    public void A_record_from_another_process_instance_does_not_count()
    {
        // Windows recicla los pids y los hwnd. Un registro viejo que quedó en el
        // store no puede rescatar a la ventana que heredó ese handle: el
        // instante de arranque del proceso es lo que distingue una instancia de
        // otra, igual que en el cache de exe y command line.
        var system = new FakeWindowSystem();
        system.Add(1, Rect.FromLtrb(0, 0, 800, 600), PopupAfterStrippingBorders);

        var styles = new StyleStore(Path.Combine(Path.GetTempPath(), "monselect-test-styles.json"));
        styles.Remember(new BorderlessRecord(
            Handle: 1,
            ProcessId: 0,
            ProcessStartTicks: 123456789,
            OriginalStyle: PopupWithCaption));

        var info = new WindowProbe(system, styles).Describe(1);

        Assert.NotNull(info);
        Assert.False(info!.IsApplicationWindow);
    }
}
