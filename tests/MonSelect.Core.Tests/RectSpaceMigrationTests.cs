using MonSelect.Core.Rules;
using MonSelect.Core.Tests.Fakes;
using MonSelect.Core.Win32;
using MonSelect.Core.Windows;

namespace MonSelect.Core.Tests;

/// <summary>
/// Los archivos version 1 guardan los rect en coordenadas del escritorio, que
/// se rompen cuando Windows reacomoda el origen de un panel. La migración los
/// pasa a coordenadas del monitor de cada regla — preservando exactamente donde
/// caen hoy — y sube el archivo a version 2.
/// </summary>
public class RectSpaceMigrationTests : IDisposable
{
    private readonly DirectoryInfo _dir = Directory.CreateTempSubdirectory("monselect-rectmig");

    private string RulesPath => Path.Combine(_dir.FullName, "rules.yaml");

    /// <param name="rect">Rect de la regla, en el YAML, tal cual.</param>
    private void WriteRules(int version, string rect, string alias = "vertical") => File.WriteAllText(
        RulesPath, $"""
        version: {version}

        monitors:
          vertical:
            path: '{FakeMonitorSystem.Vertical.Id.DevicePath}'
            label: "LG (vertical)"
          fantasma:
            path: '{FakeMonitorSystem.Disconnected.Id.DevicePath}'
            label: "El que se llevaron"

        rules:
          - name: WhatsApp
            match:
              class: WinUIDesktopWin32WindowClass
            place:
              monitor: {alias}
              state: normal
              rect: {rect}
            bleed: 1
        """);

    [Fact]
    public void Converts_a_desktop_rect_into_monitor_coordinates()
    {
        // FakeMonitorSystem.Vertical arranca en (1920,-842).
        WriteRules(version: 1, rect: "[1920, -842, 3000, 102]");

        MonSelect.Core.Rules.RectSpaceMigration.Migrate(RulesPath, new FakeMonitorSystem());

        var set = YamlStore.Load(RulesPath);
        Assert.Equal(Rect.FromLtrb(0, 0, 1080, 944), set.Rules[0].Place.Rect);
    }

    [Fact]
    public void Raises_the_file_version_so_the_engine_reads_the_new_space()
    {
        WriteRules(version: 1, rect: "[1920, -842, 3000, 102]");

        RectSpaceMigration.Migrate(RulesPath, new FakeMonitorSystem());

        Assert.Equal(RuleSet.MonitorRelativeRectVersion, YamlStore.Load(RulesPath).Version);
    }

    [Fact]
    public void The_window_lands_where_it_landed_before_the_migration()
    {
        // La conversión tiene que ser una identidad para la disposición de
        // monitores de HOY: migrar no puede mover ninguna ventana.
        WriteRules(version: 1, rect: "[1920, -842, 3000, 102]");
        var before = YamlStore.Load(RulesPath);

        RectSpaceMigration.Migrate(RulesPath, new FakeMonitorSystem());
        var after = YamlStore.Load(RulesPath);

        var monitor = FakeMonitorSystem.Vertical;
        var beforeTarget = PlacementCalculator.Compute(
            monitor, WindowState.Normal, before.Rules[0].Place.Rect, default, before.RectSpace);
        var afterTarget = PlacementCalculator.Compute(
            monitor, WindowState.Normal, after.Rules[0].Place.Rect, default, after.RectSpace);

        Assert.Equal(beforeTarget.ExpectedBounds, afterTarget.ExpectedBounds);
    }

    [Fact]
    public void Reports_what_it_converted()
    {
        WriteRules(version: 1, rect: "[1920, -842, 3000, 102]");

        var result = RectSpaceMigration.Migrate(RulesPath, new FakeMonitorSystem());

        Assert.True(result.Applied);
        var rect = Assert.Single(result.Rects);
        Assert.Equal("WhatsApp", rect.RuleName);
        Assert.Equal(Rect.FromLtrb(1920, -842, 3000, 102), rect.OldRect);
        Assert.Equal(Rect.FromLtrb(0, 0, 1080, 944), rect.NewRect);
    }

    [Fact]
    public void Refuses_to_migrate_when_a_rule_points_at_a_monitor_that_is_not_connected()
    {
        // Sin el monitor no se sabe qué origen restarle: convertir con
        // cualquier otro dejaría la ventana en el lugar equivocado la próxima
        // vez que ese monitor vuelva. Se espera; el archivo queda en version 1,
        // que sigue funcionando.
        WriteRules(version: 1, rect: "[1920, -842, 3000, 102]", alias: "fantasma");
        var before = File.ReadAllBytes(RulesPath);

        var result = RectSpaceMigration.Migrate(RulesPath, new FakeMonitorSystem());

        Assert.False(result.Applied);
        Assert.Equal(before, File.ReadAllBytes(RulesPath));
        Assert.Equal(1, YamlStore.Load(RulesPath).Version);
    }

    [Fact]
    public void Leaves_an_already_migrated_file_untouched()
    {
        WriteRules(RuleSet.MonitorRelativeRectVersion, rect: "[0, 0, 1080, 944]");
        var before = File.ReadAllBytes(RulesPath);

        var result = RectSpaceMigration.Migrate(RulesPath, new FakeMonitorSystem());

        Assert.False(result.Applied);
        Assert.Equal(before, File.ReadAllBytes(RulesPath));
    }

    [Fact]
    public void Migrates_a_file_whose_rules_have_no_rect_at_all()
    {
        File.WriteAllText(RulesPath, $"""
            version: 1

            monitors:
              vertical:
                path: '{FakeMonitorSystem.Vertical.Id.DevicePath}'
                label: "LG (vertical)"

            rules:
              - name: JDownloader2
                match:
                  class: SunAwtFrame
                place:
                  monitor: vertical
                  state: maximized
            """);

        var result = RectSpaceMigration.Migrate(RulesPath, new FakeMonitorSystem());

        Assert.True(result.Applied);
        Assert.Empty(result.Rects);
        Assert.Equal(RuleSet.MonitorRelativeRectVersion, YamlStore.Load(RulesPath).Version);
    }

    [Fact]
    public void Does_nothing_when_there_is_no_config_file_yet()
    {
        Assert.False(RectSpaceMigration.Migrate(RulesPath, new FakeMonitorSystem()).Applied);
        Assert.False(File.Exists(RulesPath));
    }

    public void Dispose() => _dir.Delete(recursive: true);
}
