using MonSelect.Core.Engine;
using MonSelect.Core.Monitors;
using MonSelect.Core.Rules;
using MonSelect.Core.Tests.Fakes;
using MonSelect.Core.Win32;
using MonSelect.Core.Windows;

public sealed class RecordingTests
{
    private sealed class StubProbe(WindowInfo info) : IWindowDescriber
    {
        public WindowInfo? Describe(nint handle) => info;
        public long StartTicksOf(uint pid) => 1;
        public int MeasureContentInset(nint handle) => 0;
    }

    [Fact]
    public async Task RealEngineAndBorderlessPlacerCannotWriteWindowsOrFiles()
    {
        var inner = new FakeWindowSystem();
        var bounds = Rect.FromLtrb(100, 100, 900, 700);
        inner.Add(7, bounds, (uint)WindowStyles.Caption);
        var system = new RecordingWindowSystem(inner);
        var path = Path.Combine(AppContext.BaseDirectory, Guid.NewGuid().ToString("N"), "borderless.json");
        var store = new StyleStore(path);
        var info = new WindowInfo(7, 8, "app.exe", "", "Clase", "Ventana", null, bounds, WindowState.Normal);
        var log = new ApplyLog();
        var engine = new RuleEngine(new StubProbe(info), new MonitorRegistry(new FakeMonitorSystem()),
            new WindowPlacer(system, store), new RetryScheduler(system, new NoDelay()), log);
        engine.UpdateRules(new RuleSet(2,
            new Dictionary<string, MonitorAlias> { ["above"] = new(FakeMonitorSystem.Above.Id.DevicePath, "arriba") },
            [new Rule("sin marco", new MatchCriteria(Exe: "app.exe"), new RulePlacement(["above"], WindowState.Borderless))]));
        Assert.Equal(ApplyResult.Resisted, await engine.HandleAsync(7, CancellationToken.None, force: true));
        Assert.Equal(4, log.Recent().Single().Attempts);
        Assert.Equal(12, system.Calls.Count);
        Assert.Empty(inner.Calls); Assert.Equal((uint)WindowStyles.Caption, inner[7].Style);
        Assert.True(store.TryGet(7, out _)); Assert.False(Directory.Exists(Path.GetDirectoryName(path)));
    }

    [Fact]
    public void StartupHealsAndMigratesInMemoryAndDefersWhenMonitorIsMissing()
    {
        var above = FakeMonitorSystem.Above;
        var oldPath = above.Id.DevicePath.Replace("aaaa", "bbbb", StringComparison.Ordinal);
        var set = new RuleSet(1,
            new Dictionary<string, MonitorAlias> { ["above"] = new(oldPath, "arriba") },
            [new Rule("rotar", new MatchCriteria(Exe: "app.exe"),
                new RulePlacement(["ABOVE", "primary"], WindowState.Normal, Rect.FromLtrb(10, -1000, 100, -900)), Apply: ApplyMode.Rotate)]);
        var prepared = PlanConfiguration.Prepare(set, new MonitorRegistry(new FakeMonitorSystem()));
        Assert.Equal(above.Id.DevicePath, prepared.Monitors["above"].Path);
        Assert.Equal(2, prepared.Version);
        Assert.Equal(Rect.FromLtrb(10, 80, 100, 180), prepared.Rules[0].Place.Rect);
        Assert.Equal(1, set.Version);
        Assert.Equal(oldPath, set.Monitors["above"].Path);
        Assert.Throws<ArgumentException>(() => PlanConfiguration.Prepare(
            set with { Rules = [set.Rules[0], set.Rules[0]] }, new MonitorRegistry(new FakeMonitorSystem())));
        var deferred = PlanConfiguration.Prepare(set, new MonitorRegistry(new FakeMonitorSystem([])));
        Assert.Equal(1, deferred.Version);
        Assert.Equal(set.Rules, deferred.Rules);
    }

    [Fact]
    public void WritesNeverReachInnerAndMatchSharedJson()
    {
        var inner = new FakeWindowSystem();
        var rect = Rect.FromLtrb(-1920, -1080, 0, 0);
        inner.Add(0xabc, rect, 123);
        var system = new RecordingWindowSystem(inner);
        system.SetSquareCorners(0xabc);
        system.SetStyle(0xabc, uint.MaxValue);
        system.ApplyFrameChange(0xabc);
        system.SetPlacement(0xabc, ShowCommand.Normal, rect);
        system.Show(0xabc, ShowCommand.Maximized);
        Assert.Empty(inner.Calls);
        Assert.Equal(123u, inner[0xabc].Style);
        Assert.All(system.Calls, c => Assert.Equal((nint)0xabc, c.Handle));
        var line = Plan.Render(0xabc, @"C:\á\app.exe", "Clase\n\"\\😀", null, system.Calls, "");
        Assert.Equal(File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "parity-fixture.jsonl")).TrimEnd(), line);
    }

    private sealed class NoDelay : IDelay
    {
        public Task WaitAsync(int milliseconds, CancellationToken ct) => Task.CompletedTask;
    }

    [Fact]
    public async Task ReadsReachInnerAndRetriesKeepAllAttempts()
    {
        var inner = new FakeWindowSystem();
        var rect = Rect.FromLtrb(1, 2, 31, 42);
        var window = inner.Add(7, rect, 123);
        window.Owned = true; window.ExStyle = 22; window.ContentInset = 2;
        var system = new RecordingWindowSystem(inner);
        Assert.True(system.IsWindow(7)); Assert.True(system.IsVisible(7));
        Assert.Equal(rect, system.GetBounds(7)); Assert.Equal(rect, system.GetVisibleBounds(7));
        Assert.Equal(123u, system.GetStyle(7)); Assert.Equal(22u, system.GetExStyle(7));
        Assert.True(system.HasOwner(7)); Assert.Equal(2, system.MeasureContentInset(7));
        var outcome = await new RetryScheduler(system, new NoDelay()).RunAsync(7, [99999, 99999, 99999],
            Rect.FromLtrb(10, 20, 50, 60), () => system.Show(7, ShowCommand.Normal), CancellationToken.None);
        Assert.Equal(3, outcome.Attempts); Assert.False(outcome.Settled);
        Assert.Equal(3, system.Calls.Count); Assert.Empty(inner.Calls);
    }

    [Fact]
    public void StylesLoadAndRememberWithoutDiskChanges()
    {
        var dir = Path.Combine(AppContext.BaseDirectory, "style-tests", Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(dir);
        var path = Path.Combine(dir, "borderless.json");
        const string original = "[{\"Handle\":7,\"ProcessId\":8,\"ProcessStartTicks\":9,\"OriginalStyle\":10}]";
        try
        {
            File.WriteAllText(path, original);
            var store = new StyleStore(path); store.Load();
            Assert.True(store.TryGet(7, out var loaded)); Assert.Equal(10u, loaded.OriginalStyle);
            store.Remember(new(8, 1, 2, 3)); store.Save();
            Assert.True(store.TryGet(8, out _)); Assert.Equal(original, File.ReadAllText(path));
            File.Delete(path); store.Save();
            Assert.False(File.Exists(path)); Assert.False(File.Exists(path + ".tmp"));
        }
        finally { Directory.Delete(dir, true); }
    }
}
