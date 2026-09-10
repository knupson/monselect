using MonSelect.Core.Monitors;
using MonSelect.Core.Rules;
using MonSelect.Core.Tests.Fakes;

namespace MonSelect.Core.Tests;

/// <summary>
/// Reinstalar el driver de video reescribe la device-instance del adaptador
/// dentro de cada monitorDevicePath, con lo que los paths guardados en
/// rules.yaml quedan viejos, y renumera los \\.\DISPLAYn, con lo que los labels
/// generados quedan mintiendo. MonitorRegistry igual resuelve por panel + UID,
/// pero el archivo seguiría desfasado para siempre; el healer lo pone al día.
/// </summary>
public class MonitorPathHealerTests : IDisposable
{
    private readonly DirectoryInfo _dir = Directory.CreateTempSubdirectory("monselect-heal");

    private string RulesPath => Path.Combine(_dir.FullName, "rules.yaml");

    /// <summary>Los paths de FakeMonitorSystem, enumerados por otro adaptador.</summary>
    private static string Stale(MonitorInfo monitor)
        => monitor.Id.DevicePath.Replace("1&aaaa&0", "7&25cebdba&0");

    private void WriteRules(string monitorsBlock) => File.WriteAllText(RulesPath, $"""
        version: 1

        monitors:
        {monitorsBlock}
        defaults:
          if_missing: skip
          retry_ms: [0, 150, 400, 800]

        rules:
          - name: JDownloader2
            match:
              exe: "C:/Program Files/JDownloader/JDownloader2.exe"
              class: SunAwtFrame
            place:
              monitor: benq
              state: maximized
        """);

    /// <summary>Path viejo y label escrito a mano: sólo hay que curar el path.</summary>
    private void WriteStaleBenq() => WriteRules($"""
          benq:
            path: '{Stale(FakeMonitorSystem.Right)}'
            label: "BenQ (derecha)"
        """);

    private static IReadOnlyList<MonitorHeal> Paths(IReadOnlyList<MonitorHeal> heals)
        => heals.Where(h => h.Field == MonitorHealField.Path).ToList();

    private static IReadOnlyList<MonitorHeal> Labels(IReadOnlyList<MonitorHeal> heals)
        => heals.Where(h => h.Field == MonitorHealField.Label).ToList();

    [Fact]
    public void Rewrites_a_stale_path_onto_the_live_one()
    {
        WriteStaleBenq();

        MonitorPathHealer.Heal(RulesPath, new FakeMonitorSystem());

        var healed = YamlStore.Load(RulesPath);
        Assert.Equal(FakeMonitorSystem.Right.Id.DevicePath, healed.Monitors["benq"].Path);
    }

    [Fact]
    public void Keeps_the_alias_its_handwritten_label_and_the_rules_that_point_at_it()
    {
        WriteStaleBenq();

        MonitorPathHealer.Heal(RulesPath, new FakeMonitorSystem());

        var healed = YamlStore.Load(RulesPath);
        Assert.Equal("BenQ (derecha)", healed.Monitors["benq"].Label);
        Assert.Equal("JDownloader2", Assert.Single(healed.Rules).Name);
        Assert.Equal("benq", Assert.Single(healed.Rules).Place.MonitorAliases[0]);
    }

    [Fact]
    public void Reports_every_path_it_healed()
    {
        WriteStaleBenq();

        var heal = Assert.Single(Paths(MonitorPathHealer.Heal(RulesPath, new FakeMonitorSystem())));

        Assert.Equal("benq", heal.Alias);
        Assert.Equal(Stale(FakeMonitorSystem.Right), heal.OldValue);
        Assert.Equal(FakeMonitorSystem.Right.Id.DevicePath, heal.NewValue);
    }

    [Fact]
    public void Leaves_the_file_untouched_when_every_path_already_matches()
    {
        WriteRules($"""
              benq:
                path: '{FakeMonitorSystem.Right.Id.DevicePath}'
                label: "BenQ (derecha)"
            """);
        var before = File.ReadAllBytes(RulesPath);

        var healed = MonitorPathHealer.Heal(RulesPath, new FakeMonitorSystem());

        Assert.Empty(healed);
        // Byte a byte: un rewrite inútil reformatearía el archivo que el dueño
        // mantiene a mano y dispararía un reload de más en el FileSystemWatcher.
        Assert.Equal(before, File.ReadAllBytes(RulesPath));
    }

    [Fact]
    public void Leaves_alone_an_alias_whose_panel_is_not_connected()
    {
        WriteRules($"""
              benq:
                path: '{FakeMonitorSystem.Disconnected.Id.DevicePath}'
                label: "El que se llevaron"
            """);
        var before = File.ReadAllBytes(RulesPath);

        Assert.Empty(MonitorPathHealer.Heal(RulesPath, new FakeMonitorSystem()));
        Assert.Equal(before, File.ReadAllBytes(RulesPath));
    }

    [Fact]
    public void Leaves_alone_an_alias_whose_stable_key_is_ambiguous()
    {
        WriteStaleBenq();
        var before = File.ReadAllBytes(RulesPath);

        // Dos monitores conectados con el mismo panel y el mismo UID: no hay
        // forma de saber a cuál apuntaba el alias, así que no se toca.
        var twins = new FakeMonitorSystem(new[]
        {
            FakeMonitorSystem.Right,
            FakeMonitorSystem.Right with
            {
                Id = new MonitorId(@"\\?\DISPLAY#BNQ7820#9&bbbb&0&UID268#{guid}"),
                GdiName = @"\\.\DISPLAY8",
            },
        });

        Assert.Empty(MonitorPathHealer.Heal(RulesPath, twins));
        Assert.Equal(before, File.ReadAllBytes(RulesPath));
    }

    [Fact]
    public void Heals_every_stale_alias_in_one_pass()
    {
        WriteRules($"""
              benq:
                path: '{Stale(FakeMonitorSystem.Right)}'
                label: "BenQ (derecha)"
              vertical:
                path: '{Stale(FakeMonitorSystem.Vertical)}'
                label: "LG (vertical)"
            """);

        var healed = MonitorPathHealer.Heal(RulesPath, new FakeMonitorSystem());

        Assert.Equal(2, Paths(healed).Count);
        var set = YamlStore.Load(RulesPath);
        Assert.Equal(FakeMonitorSystem.Right.Id.DevicePath, set.Monitors["benq"].Path);
        Assert.Equal(FakeMonitorSystem.Vertical.Id.DevicePath, set.Monitors["vertical"].Path);
    }

    [Fact]
    public void Does_nothing_when_there_is_no_config_file_yet()
    {
        Assert.Empty(MonitorPathHealer.Heal(RulesPath, new FakeMonitorSystem()));
        Assert.False(File.Exists(RulesPath));
    }

    // --- Labels. Los genera MonSelect con el número de \\.\DISPLAYn, que
    // Windows reasigna: después del cambio de driver del dueño, el alias
    // 'display2' apuntaba al panel que ahora es \\.\DISPLAY3 y su label decía
    // "DISPLAY2 1920x1080". No afecta la colocación, pero es lo que se lee en
    // la GUI para decidir a qué monitor mandar una ventana.

    [Fact]
    public void Refreshes_a_generated_label_that_went_stale()
    {
        // FakeMonitorSystem.Right es \\.\DISPLAY4 de 1920x1080; el label dice
        // DISPLAY9, o sea que quedó de una enumeración anterior.
        WriteRules($"""
              benq:
                path: '{FakeMonitorSystem.Right.Id.DevicePath}'
                label: "DISPLAY9 1920x1080"
            """);

        var healed = MonitorPathHealer.Heal(RulesPath, new FakeMonitorSystem());

        Assert.Equal("DISPLAY4 1920x1080", YamlStore.Load(RulesPath).Monitors["benq"].Label);
        var heal = Assert.Single(Labels(healed));
        Assert.Equal("DISPLAY9 1920x1080", heal.OldValue);
        Assert.Equal("DISPLAY4 1920x1080", heal.NewValue);
    }

    [Fact]
    public void Never_overwrites_a_label_that_a_person_wrote()
    {
        // "BenQ (derecha)" no tiene la forma de un label generado, así que es
        // del usuario: pisarlo sería perder información que MonSelect no puede
        // recuperar, y el label no sirve para nada más que para leerlo.
        WriteStaleBenq();

        var healed = MonitorPathHealer.Heal(RulesPath, new FakeMonitorSystem());

        Assert.Empty(Labels(healed));
        Assert.Equal("BenQ (derecha)", YamlStore.Load(RulesPath).Monitors["benq"].Label);
    }

    [Fact]
    public void Refreshes_a_stale_label_even_when_the_path_is_already_exact()
    {
        // Reconectar un monitor a otro puerto renumera los DISPLAYn sin tocar
        // el device path, así que el label puede quedar viejo solo.
        WriteRules($"""
              benq:
                path: '{FakeMonitorSystem.Right.Id.DevicePath}'
                label: "DISPLAY4 1024x768"
            """);

        var healed = MonitorPathHealer.Heal(RulesPath, new FakeMonitorSystem());

        Assert.Empty(Paths(healed));
        Assert.Single(Labels(healed));
        Assert.Equal("DISPLAY4 1920x1080", YamlStore.Load(RulesPath).Monitors["benq"].Label);
    }

    [Fact]
    public void Marks_the_primary_monitor_in_a_refreshed_label()
    {
        WriteRules($"""
              principal:
                path: '{FakeMonitorSystem.Primary.Id.DevicePath}'
                label: "DISPLAY7 800x600"
            """);

        MonitorPathHealer.Heal(RulesPath, new FakeMonitorSystem());

        Assert.Equal(
            "DISPLAY1 1920x1080 (principal)",
            YamlStore.Load(RulesPath).Monitors["principal"].Label);
    }

    public void Dispose() => _dir.Delete(recursive: true);
}
