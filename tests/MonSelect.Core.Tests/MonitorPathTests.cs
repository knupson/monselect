using MonSelect.Core.Monitors;

namespace MonSelect.Core.Tests;

/// <summary>
/// El monitorDevicePath no es una clave atómica: el tramo del medio es la
/// device-instance del enumerador del adaptador y cambia con una reinstalación
/// de driver o un cambio de GPU. Estos tests fijan qué parte del path sobrevive
/// a eso — lo que se midió en el equipo del dueño el 2026-09-10, donde los
/// cuatro paneles pasaron de '7&25cebdba&0' a '7&14843091&0' conservando su
/// id de panel EDID y su UID.
/// </summary>
public class MonitorPathTests
{
    private const string BeforeDriverChange =
        @"\\?\DISPLAY#RDG3150#7&25cebdba&0&UID256#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}";

    private const string AfterDriverChange =
        @"\\?\DISPLAY#RDG3150#7&14843091&0&UID256#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}";

    [Fact]
    public void The_stable_key_survives_a_change_of_adapter_instance()
    {
        Assert.Equal(
            MonitorPath.StableKeyOf(BeforeDriverChange),
            MonitorPath.StableKeyOf(AfterDriverChange));
    }

    [Fact]
    public void The_stable_key_is_not_null_for_a_well_formed_path()
    {
        Assert.NotNull(MonitorPath.StableKeyOf(BeforeDriverChange));
    }

    [Fact]
    public void Two_identical_panels_on_different_ports_have_different_keys()
    {
        var uid256 = MonitorPath.StableKeyOf(@"\\?\DISPLAY#RDG3150#1&aaaa&0&UID256#{guid}");
        var uid260 = MonitorPath.StableKeyOf(@"\\?\DISPLAY#RDG3150#1&aaaa&0&UID260#{guid}");

        Assert.NotEqual(uid256, uid260);
    }

    [Fact]
    public void Different_panels_on_the_same_port_have_different_keys()
    {
        var lg = MonitorPath.StableKeyOf(@"\\?\DISPLAY#GSM57EE#1&aaaa&0&UID264#{guid}");
        var benq = MonitorPath.StableKeyOf(@"\\?\DISPLAY#BNQ7820#1&aaaa&0&UID264#{guid}");

        Assert.NotEqual(lg, benq);
    }

    [Fact]
    public void The_key_ignores_case_like_the_rest_of_the_path_comparisons()
    {
        Assert.Equal(
            MonitorPath.StableKeyOf(BeforeDriverChange),
            MonitorPath.StableKeyOf(BeforeDriverChange.ToUpperInvariant()));
    }

    [Theory]
    [InlineData(null)]
    [InlineData("")]
    [InlineData("   ")]
    // Sin el token UID no se puede saber de qué salida del adaptador vino.
    [InlineData(@"\\?\DISPLAY#RDG3150#7&25cebdba&0#{guid}")]
    // Sin id de panel: sólo dos segmentos.
    [InlineData(@"\\?\DISPLAY#UID256")]
    // Algo que no es un device path en absoluto: un alias mal copiado, p.ej.
    [InlineData("display3")]
    public void An_unparseable_path_has_no_stable_key(string? path)
    {
        Assert.Null(MonitorPath.StableKeyOf(path));
    }

    [Fact]
    public void A_uid_that_is_not_a_number_is_not_a_uid()
    {
        Assert.Null(MonitorPath.StableKeyOf(@"\\?\DISPLAY#RDG3150#7&aaaa&0&UIDxyz#{guid}"));
    }
}
