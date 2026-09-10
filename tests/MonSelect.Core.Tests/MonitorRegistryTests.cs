using MonSelect.Core.Monitors;
using MonSelect.Core.Tests.Fakes;
using MonSelect.Core.Win32;

namespace MonSelect.Core.Tests;

public class MonitorRegistryTests
{
    private static MonitorRegistry NewRegistry() => new(new FakeMonitorSystem());

    [Fact]
    public void Resolves_a_connected_monitor_by_device_path()
    {
        var found = NewRegistry().Resolve(
            FakeMonitorSystem.Right.Id, IfMissing.Skip, Rect.FromLtrb(0, 0, 100, 100));

        Assert.NotNull(found);
        Assert.Equal(@"\\.\DISPLAY4", found!.GdiName);
    }

    [Fact]
    public void Device_paths_compare_case_insensitively()
    {
        var upper = new MonitorId(FakeMonitorSystem.Right.Id.DevicePath.ToUpperInvariant());

        Assert.NotNull(NewRegistry().Resolve(upper, IfMissing.Skip, default));
    }

    [Fact]
    public void Skip_returns_null_when_the_monitor_is_absent()
    {
        var found = NewRegistry().Resolve(
            FakeMonitorSystem.Disconnected.Id, IfMissing.Skip, Rect.FromLtrb(0, 0, 100, 100));

        Assert.Null(found);
    }

    [Fact]
    public void Primary_policy_falls_back_to_the_primary_monitor()
    {
        var found = NewRegistry().Resolve(
            FakeMonitorSystem.Disconnected.Id, IfMissing.Primary, Rect.FromLtrb(0, 0, 100, 100));

        Assert.NotNull(found);
        Assert.True(found!.IsPrimary);
    }

    [Fact]
    public void Nearest_policy_picks_the_monitor_closest_to_the_anchor()
    {
        // Ancla dentro de DISPLAY4, a la derecha del todo.
        var anchor = Rect.FromLtrb(4000, 400, 4400, 700);

        var found = NewRegistry().Resolve(FakeMonitorSystem.Disconnected.Id, IfMissing.Nearest, anchor);

        Assert.NotNull(found);
        Assert.Equal(@"\\.\DISPLAY4", found!.GdiName);
    }

    [Fact]
    public void Nearest_policy_handles_anchors_in_negative_coordinate_space()
    {
        // Ancla dentro de DISPLAY2, que vive enteramente en Y negativo.
        var anchor = Rect.FromLtrb(200, -900, 600, -600);

        var found = NewRegistry().Resolve(FakeMonitorSystem.Disconnected.Id, IfMissing.Nearest, anchor);

        Assert.NotNull(found);
        Assert.Equal(@"\\.\DISPLAY2", found!.GdiName);
    }

    [Fact]
    public void Primary_returns_the_flagged_monitor()
    {
        Assert.Equal(@"\\.\DISPLAY1", NewRegistry().Primary()!.GdiName);
    }

    [Fact]
    public void Primary_returns_null_when_no_monitor_is_flagged()
    {
        var registry = new MonitorRegistry(
            new FakeMonitorSystem(new[] { FakeMonitorSystem.Right }));

        Assert.Null(registry.Primary());
    }

    // --- Identidad tolerante al cambio de adaptador. El path que guarda
    // rules.yaml lleva la device-instance del enumerador, que cambia al
    // reinstalar el driver de video; ver MonitorPath. Sin estos escalones, un
    // cambio de driver deja el ruleset entero sin resolver.

    /// <summary>El mismo panel en el mismo puerto, enumerado por otro adaptador.</summary>
    private static MonitorId AfterDriverChange(MonitorInfo monitor)
        => new(monitor.Id.DevicePath.Replace("1&aaaa&0", "7&14843091&0"));

    [Fact]
    public void Resolves_a_monitor_whose_adapter_instance_changed()
    {
        var found = NewRegistry().Resolve(
            AfterDriverChange(FakeMonitorSystem.Right), IfMissing.Skip, default);

        Assert.NotNull(found);
        Assert.Equal(@"\\.\DISPLAY4", found!.GdiName);
    }

    [Fact]
    public void Reports_when_the_match_came_from_the_stable_key_and_not_from_the_path()
    {
        var resolution = NewRegistry().ResolveDetailed(
            AfterDriverChange(FakeMonitorSystem.Right), IfMissing.Skip, default);

        Assert.Equal(MonitorMatch.StableKey, resolution.Match);
        Assert.Equal(@"\\.\DISPLAY4", resolution.Monitor!.GdiName);
    }

    [Fact]
    public void Reports_an_exact_path_match_as_exact()
    {
        var resolution = NewRegistry().ResolveDetailed(
            FakeMonitorSystem.Right.Id, IfMissing.Skip, default);

        Assert.Equal(MonitorMatch.Exact, resolution.Match);
    }

    [Fact]
    public void An_exact_path_wins_over_another_monitor_with_the_same_stable_key()
    {
        // Mismo panel y mismo UID que Right, enumerado distinto. No debería
        // poder pasar en hardware real, pero si pasa gana el path exacto.
        var twin = FakeMonitorSystem.Right with
        {
            Id = AfterDriverChange(FakeMonitorSystem.Right),
            GdiName = @"\\.\DISPLAY8",
        };

        var registry = new MonitorRegistry(
            new FakeMonitorSystem(new[] { twin, FakeMonitorSystem.Right }));

        var resolution = registry.ResolveDetailed(FakeMonitorSystem.Right.Id, IfMissing.Skip, default);

        Assert.Equal(MonitorMatch.Exact, resolution.Match);
        Assert.Equal(@"\\.\DISPLAY4", resolution.Monitor!.GdiName);
    }

    [Fact]
    public void Two_connected_monitors_with_the_same_stable_key_are_treated_as_absent()
    {
        // Empate: no hay forma de saber cuál de los dos quiso el usuario, y
        // adivinar mandaría la ventana al monitor equivocado.
        var registry = new MonitorRegistry(
            new FakeMonitorSystem(new[]
            {
                FakeMonitorSystem.Right with { Id = AfterDriverChange(FakeMonitorSystem.Right) },
                FakeMonitorSystem.Right with
                {
                    Id = new MonitorId(@"\\?\DISPLAY#BNQ7820#9&bbbb&0&UID268#{guid}"),
                    GdiName = @"\\.\DISPLAY8",
                },
            }));

        var resolution = registry.ResolveDetailed(FakeMonitorSystem.Right.Id, IfMissing.Skip, default);

        Assert.Equal(MonitorMatch.None, resolution.Match);
        Assert.Null(resolution.Monitor);
    }

    [Fact]
    public void A_stable_key_tie_still_honours_the_if_missing_policy()
    {
        var registry = new MonitorRegistry(
            new FakeMonitorSystem(new[]
            {
                FakeMonitorSystem.Primary,
                FakeMonitorSystem.Right with { Id = AfterDriverChange(FakeMonitorSystem.Right) },
                FakeMonitorSystem.Right with
                {
                    Id = new MonitorId(@"\\?\DISPLAY#BNQ7820#9&bbbb&0&UID268#{guid}"),
                    GdiName = @"\\.\DISPLAY8",
                },
            }));

        var resolution = registry.ResolveDetailed(FakeMonitorSystem.Right.Id, IfMissing.Primary, default);

        Assert.Equal(MonitorMatch.Fallback, resolution.Match);
        Assert.True(resolution.Monitor!.IsPrimary);
    }

    [Fact]
    public void A_path_without_a_stable_key_only_matches_exactly()
    {
        var resolution = NewRegistry().ResolveDetailed(new MonitorId("display4"), IfMissing.Skip, default);

        Assert.Equal(MonitorMatch.None, resolution.Match);
        Assert.Null(resolution.Monitor);
    }

    [Fact]
    public void Reports_a_policy_fallback_as_fallback()
    {
        var resolution = NewRegistry().ResolveDetailed(
            FakeMonitorSystem.Disconnected.Id, IfMissing.Primary, default);

        Assert.Equal(MonitorMatch.Fallback, resolution.Match);
    }
}
