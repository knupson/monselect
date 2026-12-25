using System.Globalization;
using System.Text;
using MonSelect.Core.Engine;
using MonSelect.Core.Monitors;
using MonSelect.Core.Rules;
using MonSelect.Core.Win32;
using MonSelect.Core.Windows;

public static class Plan
{
    private sealed class ObservingProbe(WindowProbe inner) : IWindowDescriber
    {
        public WindowInfo? Last { get; private set; }
        public void Clear() => Last = null;
        public WindowInfo? Describe(nint h) => Last = inner.Describe(h);
        public long StartTicksOf(uint pid) => inner.StartTicksOf(pid);
        public int MeasureContentInset(nint h) => inner.MeasureContentInset(h);
    }
    private sealed class NoDelay : IDelay
    {
        public Task WaitAsync(int milliseconds, CancellationToken ct) => Task.CompletedTask;
    }

    public static async Task RunAsync(string? path)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        Console.OutputEncoding = new UTF8Encoding(false);
        Console.Out.NewLine = "\n";
        var appDir = Path.Combine(Environment.GetEnvironmentVariable("APPDATA")
            ?? throw new InvalidOperationException("No está definido APPDATA"), "MonSelect");
        path ??= Path.Combine(appDir, "rules.yaml");
        // No Bootstrap: crea configs, migra, cura paths y conecta un log a disco.
        if (!File.Exists(path)) throw new FileNotFoundException("No existe rules.yaml", path);
        var set = YamlStore.Load(path);
        var styles = new StyleStore(Path.Combine(appDir, "borderless.json"));
        styles.Load();
        var system = new RecordingWindowSystem(new Win32WindowSystem());
        var probe = new ObservingProbe(new WindowProbe(system, styles));
        var log = new ApplyLog();
        var registry = new MonitorRegistry(new Win32MonitorSystem());
        set = PlanConfiguration.Prepare(set, registry);
        var engine = new RuleEngine(probe, registry,
            new WindowPlacer(system, styles), new RetryScheduler(system, new NoDelay()), log);
        engine.UpdateRules(set);
        var handles = new List<nint>();
        // Mismo filtro y orden de EnumWindows que TopLevelWindows de la app.
        NativeMethods.EnumWindows((h, _) =>
        {
            if (NativeMethods.IsWindowVisible(h) && NativeMethods.GetWindowTextLengthW(h) > 0) handles.Add(h);
            return true;
        }, 0);
        var lines = new List<(nint Handle, string Line)>();
        foreach (var h in handles)
        {
            probe.Clear();
            ApplyEntry? entry = null;
            void Capture(ApplyEntry value) => entry = value;
            log.EntryAdded += Capture;
            var start = system.Calls.Count;
            var result = await engine.HandleAsync(h, CancellationToken.None, force: true);
            log.EntryAdded -= Capture;
            var info = probe.Last;
            var reason = SkipReason(info, result, entry);
            lines.Add((h, Render(h, info?.ExePath, info?.ClassName ?? "", entry?.RuleName,
                system.Calls.Skip(start), reason)));
        }
        foreach (var row in lines.OrderBy(r => (ulong)r.Handle)) Console.WriteLine(row.Line);
    }

    public static string SkipReason(WindowInfo? info, ApplyResult result, ApplyEntry? entry)
        => info is null ? "window_unavailable" : !info.IsApplicationWindow ? "not_application_window"
        : entry?.Detail?.StartsWith("error:", StringComparison.Ordinal) == true ? "engine_error"
        : result switch
        {
            ApplyResult.NoMatch => "no_match",
            ApplyResult.Ignored => "first_already_seen",
            ApplyResult.Skipped => entry?.Detail?.Contains("no está declarado", StringComparison.Ordinal) == true
                ? "alias_not_declared" : "monitor_missing",
            _ => ""
        };

    public static string Render(nint hwnd, string? exe, string cls, string? rule,
        IEnumerable<RecordedCall> calls, string reason)
        => $"{{\"hwnd\":\"0x{(ulong)hwnd:x}\",\"exe\":{Quote(exe)},\"class\":{Quote(cls)},\"rule\":{Quote(rule)},\"calls\":["
            + string.Join(",", calls.Select(c => $"{{\"op\":{Quote(c.Op)},\"args\":{c.Args}}}"))
            + $"],\"skip_reason\":{Quote(reason)}}}";

    // UTF-8 literal, escapes JSON mínimos, controles siempre como \u00xx.
    public static string Quote(string? value)
    {
        if (value is null) return "null";
        var b = new StringBuilder("\"");
        foreach (var ch in value)
            if (ch is '"' or '\\') b.Append('\\').Append(ch);
            else if (ch < 32 || char.IsSurrogate(ch)) b.Append("\\u").Append(((int)ch).ToString("x4"));
            else b.Append(ch);
        return b.Append('"').ToString();
    }
}
