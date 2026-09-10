using MonSelect.Core.Rules;
using MonSelect.Core.Win32;
using MonSelect.Core.Windows;

namespace MonSelect.Core.Tests;

public class WindowToRuleTests
{
    /// <summary>Bounds del monitor 'benq' del layout de FakeMonitorSystem.</summary>
    private static readonly Rect Benq = Rect.FromLtrb(3000, 0, 4920, 1080);

    /// <summary>El panel vertical, con su origen en Y negativo.</summary>
    private static readonly Rect Vertical = Rect.FromLtrb(1920, -842, 3000, 1078);

    // El command line crudo, como lo devuelve el PEB (ProcessQuery.GetCommandLine):
    // el ejecutable primero — acá entre comillas, como Windows lo arma cuando el
    // path tiene espacios — y recién después los argumentos.
    private static WindowInfo MakeWindow(WindowState state = WindowState.Normal)
        => new(
            Handle: 42,
            ProcessId: 100,
            ExePath: @"C:\Program Files\RustDesk\rustdesk.exe",
            CommandLine: "\"C:\\Program Files\\RustDesk\\rustdesk.exe\" --connect 123456789",
            ClassName: "RustdeskMultiWindow",
            Title: "WK-EJEMPLO-01 - Remote Desktop - RustDesk",
            Aumid: null,
            Bounds: Rect.FromLtrb(3000, 0, 4920, 1080),
            CurrentState: state);

    [Fact]
    public void Matches_on_exe_and_class_by_default()
    {
        var rule = WindowToRule.Convert(
            MakeWindow(), Rect.FromLtrb(3000, 0, 4920, 1080), Benq, "benq", "RustDesk",
            includeCommandLine: false, includeTitle: false);

        Assert.Equal(@"C:\Program Files\RustDesk\rustdesk.exe", rule.Match.Exe);
        Assert.Equal("RustdeskMultiWindow", rule.Match.ClassName);
        Assert.Null(rule.Match.CommandLine);
        Assert.Null(rule.Match.Title);
    }

    [Fact]
    public void Command_line_captures_only_the_arguments_not_the_quoted_exe_when_asked()
    {
        var rule = WindowToRule.Convert(
            MakeWindow(), Rect.FromLtrb(3000, 0, 4920, 1080), Benq, "benq", "RustDesk",
            includeCommandLine: true, includeTitle: false);

        Assert.Equal("--connect 123456789", rule.Match.CommandLine);
    }

    [Fact]
    public void A_process_launched_with_no_arguments_gets_no_command_line_criterion()
    {
        var window = MakeWindow() with
        {
            CommandLine = "\"C:\\Program Files\\JDownloader\\JDownloader2.exe\" ",
        };

        var rule = WindowToRule.Convert(
            window, Rect.FromLtrb(3000, 0, 4920, 1080), Benq, "benq", "n",
            includeCommandLine: true, includeTitle: false);

        Assert.Null(rule.Match.CommandLine);
    }

    [Fact]
    public void A_command_line_override_is_used_verbatim_instead_of_the_derived_arguments()
    {
        var rule = WindowToRule.Convert(
            MakeWindow(), Rect.FromLtrb(3000, 0, 4920, 1080), Benq, "benq", "n",
            includeCommandLine: true, includeTitle: false, commandLineArguments: "--headless");

        Assert.Equal("--headless", rule.Match.CommandLine);
    }

    [Fact]
    public void Derives_an_unanchored_regex_from_the_stable_part_of_the_title_when_no_override_is_given()
    {
        // El resto del título — versión, banner de notificación transitorio —
        // cambia todo el tiempo; sólo "JDownloader" es estable.
        var window = MakeWindow() with { Title = "JDownloader 2 - ¡Actualizaciones Disponibles!" };

        var rule = WindowToRule.Convert(
            window, Rect.FromLtrb(3000, 0, 4920, 1080), Benq, "benq", "n",
            includeCommandLine: false, includeTitle: true);

        Assert.Equal("JDownloader", rule.Match.Title);
        Assert.Equal(WindowToRule.DefaultTitleRegex(window.Title), rule.Match.Title);

        // Y sigue matcheando después de que el título vuelva a la normalidad,
        // sin el banner — porque nunca estuvo anclado con ^...$.
        Assert.Matches(rule.Match.Title!, window.Title);
        Assert.Matches(rule.Match.Title!, "JDownloader 2");
    }

    [Fact]
    public void The_derived_title_regex_only_escapes_regex_metacharacters_not_spaces()
    {
        var window = MakeWindow() with { Title = "Weird [Title] (with) special.chars" };

        var rule = WindowToRule.Convert(
            window, Rect.FromLtrb(3000, 0, 4920, 1080), Benq, "benq", "n",
            includeCommandLine: false, includeTitle: true);

        // La parte estable es sólo "Weird" (letras hasta el primer no-letra);
        // no queda ningún metacaracter de regex ["[", "(", "."] adentro.
        Assert.Equal("Weird", rule.Match.Title);
        Assert.Matches(rule.Match.Title!, window.Title);
    }

    [Fact]
    public void A_title_with_no_leading_letters_has_no_suggested_default()
    {
        var window = MakeWindow() with { Title = "7-Zip File Manager" };

        Assert.Equal("", WindowToRule.SuggestedTitleSubstring(window.Title));
    }

    [Fact]
    public void A_title_override_is_used_verbatim_instead_of_the_derived_regex()
    {
        var rule = WindowToRule.Convert(
            MakeWindow(), Rect.FromLtrb(3000, 0, 4920, 1080), Benq, "benq", "n",
            includeCommandLine: false, includeTitle: true, titleRegex: "^WK-EJEMPLO-01.*");

        Assert.Equal("^WK-EJEMPLO-01.*", rule.Match.Title);
    }

    [Fact]
    public void The_alias_and_state_are_taken_from_the_window()
    {
        var rule = WindowToRule.Convert(
            MakeWindow(WindowState.Maximized), Rect.FromLtrb(3000, 0, 4920, 1080), Benq, "benq", "n",
            includeCommandLine: false, includeTitle: false);

        Assert.Equal(new[] { "benq" }, rule.Place.MonitorAliases);
        Assert.Equal(WindowState.Maximized, rule.Place.State);
    }

    [Fact]
    public void A_normal_window_captures_the_visible_bounds_not_the_outer_bounds()
    {
        var visible = Rect.FromLtrb(3057, 253, 4486, 857);

        var rule = WindowToRule.Convert(
            MakeWindow(WindowState.Normal), visible, Benq, "benq", "n",
            includeCommandLine: false, includeTitle: false);

        // Relativo al origen del monitor (3000,0): 3057-3000 = 57.
        Assert.Equal(Rect.FromLtrb(57, 253, 1486, 857), rule.Place.Rect);
    }

    // --- El rect se guarda relativo al monitor donde se capturó. Guardarlo en
    // coordenadas del escritorio lo ataba a la disposición de ese momento: el
    // 2026-09-10 un cambio de driver corrió el panel vertical del dueño 4px y
    // sus tres reglas quedaron con una franja de escritorio a la vista.

    [Fact]
    public void The_captured_rect_is_stored_relative_to_the_monitor_it_was_captured_on()
    {
        // Ventana pegada al borde superior del panel vertical.
        var visible = Rect.FromLtrb(1920, -842, 3000, 102);

        var rule = WindowToRule.Convert(
            MakeWindow(WindowState.Normal), visible, Vertical, "vertical", "n",
            includeCommandLine: false, includeTitle: false);

        Assert.Equal(Rect.FromLtrb(0, 0, 1080, 944), rule.Place.Rect);
    }

    [Fact]
    public void A_rect_captured_on_a_monitor_at_the_desktop_origin_is_unchanged()
    {
        var visible = Rect.FromLtrb(100, 100, 900, 700);

        var rule = WindowToRule.Convert(
            MakeWindow(WindowState.Normal), visible, Rect.FromLtrb(0, 0, 1920, 1080),
            "primary", "n", includeCommandLine: false, includeTitle: false);

        Assert.Equal(visible, rule.Place.Rect);
    }

    // --- Apps que se autoactualizan. Guardan la versión adentro del path del
    // exe, así que una regla con el path exacto se rompe sola en el próximo
    // update: el 2026-09-10 las reglas de Discord (app-1.0.9255 -> ...9256) y
    // de Claude Desktop (Claude_1.40609.0.0 -> Claude_1.49585.0.0) del dueño
    // apuntaban a versiones que ya no existían en el disco. La captura escribe
    // un regex que ignora sólo el tramo de versión.

    private const string DiscordExe =
        @"C:\Users\KnuPwns\AppData\Local\Discord\app-1.0.9256\Discord.exe";

    private const string ClaudeExe =
        @"C:\Program Files\WindowsApps\Claude_1.49585.0.0_x64__pzs8sxrjxfjjc\app\claude.exe";

    private static Rule CaptureOf(string exe, bool versionAgnosticExe = true)
        => WindowToRule.Convert(
            MakeWindow(WindowState.Maximized) with { ExePath = exe },
            Rect.FromLtrb(3000, 0, 4920, 1080), Benq, "benq", "n",
            includeCommandLine: false, includeTitle: false,
            versionAgnosticExe: versionAgnosticExe);

    private static bool Matches(Rule rule, string exe)
        => RuleMatcher.Matches(
            rule, MakeWindow(WindowState.Maximized) with { ExePath = exe });

    [Fact]
    public void A_squirrel_app_is_captured_with_its_version_segment_wildcarded()
    {
        var rule = CaptureOf(DiscordExe);

        Assert.Equal(
            @"/^C:\\Users\\KnuPwns\\AppData\\Local\\Discord\\app-[\d.]+\\Discord\.exe$/",
            rule.Match.Exe);
    }

    [Fact]
    public void A_captured_squirrel_rule_survives_the_next_update()
    {
        var rule = CaptureOf(DiscordExe);

        Assert.True(Matches(rule, DiscordExe));
        Assert.True(Matches(rule, DiscordExe.Replace("1.0.9256", "1.0.9300")));
        Assert.True(Matches(rule, DiscordExe.Replace("1.0.9256", "2.0")));
    }

    [Fact]
    public void A_captured_squirrel_rule_does_not_match_another_app()
    {
        var rule = CaptureOf(DiscordExe);

        Assert.False(Matches(rule, @"C:\Users\KnuPwns\AppData\Local\Slack\app-4.0.1\slack.exe"));
        // Mismo directorio de versión, otro ejecutable adentro: Squirrel deja
        // varios exe en app-<ver> (el updater, el crash handler).
        Assert.False(Matches(
            rule, @"C:\Users\KnuPwns\AppData\Local\Discord\app-1.0.9256\Update.exe"));
    }

    [Fact]
    public void A_store_app_keeps_its_publisher_id_and_wildcards_only_the_version()
    {
        var rule = CaptureOf(ClaudeExe);

        Assert.Equal(
            @"/^C:\\Program Files\\WindowsApps\\Claude_[\d.]+_x64__pzs8sxrjxfjjc\\app\\claude\.exe$/",
            rule.Match.Exe);
        Assert.True(Matches(rule, ClaudeExe));
        Assert.True(Matches(rule, ClaudeExe.Replace("1.49585.0.0", "1.50000.1.0")));
    }

    [Fact]
    public void A_store_app_from_another_publisher_does_not_match()
    {
        var rule = CaptureOf(ClaudeExe);

        Assert.False(Matches(
            rule,
            @"C:\Program Files\WindowsApps\Claude_1.49585.0.0_x64__otropublisher\app\claude.exe"));
    }

    [Fact]
    public void A_path_with_no_version_segment_is_captured_verbatim()
    {
        // Chrome, RustDesk, JDownloader, Spotify: el path no lleva versión, así
        // que un regex sólo agregaría ruido y una forma más de equivocarse.
        var rule = CaptureOf(@"C:\Program Files\Google\Chrome\Application\chrome.exe");

        Assert.Equal(@"C:\Program Files\Google\Chrome\Application\chrome.exe", rule.Match.Exe);
    }

    [Fact]
    public void The_version_wildcard_can_be_turned_off()
    {
        var rule = CaptureOf(DiscordExe, versionAgnosticExe: false);

        Assert.Equal(DiscordExe, rule.Match.Exe);
    }

    [Fact]
    public void A_window_whose_exe_could_not_be_read_captures_no_exe_criterion()
    {
        var rule = WindowToRule.Convert(
            MakeWindow(WindowState.Maximized) with { ExePath = null },
            Rect.FromLtrb(3000, 0, 4920, 1080), Benq, "benq", "n",
            includeCommandLine: false, includeTitle: false);

        Assert.Null(rule.Match.Exe);
    }

    [Theory]
    [InlineData(WindowState.Maximized)]
    [InlineData(WindowState.Minimized)]
    [InlineData(WindowState.Borderless)]
    public void Only_normal_windows_carry_an_explicit_rect(WindowState state)
    {
        var rule = WindowToRule.Convert(
            MakeWindow(state), Rect.FromLtrb(3057, 253, 4486, 857), Benq, "benq", "n",
            includeCommandLine: false, includeTitle: false);

        Assert.Null(rule.Place.Rect);
    }

    [Fact]
    public void The_rule_name_comes_from_the_caller_not_the_window_title()
    {
        var rule = WindowToRule.Convert(
            MakeWindow(), Rect.FromLtrb(3000, 0, 4920, 1080), Benq, "benq", "RustDesk EJEMPLO-01",
            includeCommandLine: false, includeTitle: false);

        Assert.Equal("RustDesk EJEMPLO-01", rule.Name);
    }

    // --- F2/F3: la captura guiada tiene que reproducir exactamente los mismos
    // píxeles al aplicar la regla. El rect que se guarda es el visible
    // CAPTURADO encogido por el bleed medido (WindowPlacer.ExpandForBleed lo
    // vuelve a expandir al aplicar), y el bleed se graba explícito — no
    // "auto" — para no depender de una remedición futura.

    [Fact]
    public void A_captured_rect_is_shrunk_by_the_measured_bleed()
    {
        var captured = Rect.FromLtrb(1919, -843, 3001, 103); // lo que se ve, borde incluido

        var rule = WindowToRule.Convert(
            MakeWindow(), captured, Vertical, "vertical", "n",
            includeCommandLine: false, includeTitle: false, bleed: 1);

        // Encogido 1px por lado y llevado al origen del panel (1920,-842).
        Assert.Equal(Rect.FromLtrb(0, 0, 1080, 944), rule.Place.Rect);
    }

    [Fact]
    public void The_measured_bleed_is_recorded_explicitly_on_the_rule_not_as_auto()
    {
        var rule = WindowToRule.Convert(
            MakeWindow(), Rect.FromLtrb(3000, 0, 4920, 1080), Benq, "benq", "n",
            includeCommandLine: false, includeTitle: false, bleed: 2);

        Assert.Equal(2, rule.Bleed);
    }

    [Fact]
    public void Zero_bleed_does_not_shrink_the_captured_rect()
    {
        var captured = Rect.FromLtrb(3000, 0, 4920, 1080);

        var rule = WindowToRule.Convert(
            MakeWindow(), captured, Benq, "benq", "n",
            includeCommandLine: false, includeTitle: false, bleed: 0);

        // El monitor entero, sin encoger: relativo al origen es (0,0)-(1920,1080).
        Assert.Equal(Rect.FromLtrb(0, 0, 1920, 1080), rule.Place.Rect);
        Assert.Equal(0, rule.Bleed);
    }

    [Fact]
    public void An_unresolved_monitor_alias_throws_instead_of_writing_a_broken_rule()
    {
        Assert.Throws<ArgumentException>(() => WindowToRule.Convert(
            MakeWindow(), Rect.FromLtrb(3000, 0, 4920, 1080), Benq, monitorAlias: "",
            ruleName: "n", includeCommandLine: false, includeTitle: false));
    }
}
