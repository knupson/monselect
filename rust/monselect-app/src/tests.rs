use crate::{
    apply_log_file::{
        ApplyLogFile, format_entry_line, format_iso8601_roundtrip, format_note_line, hex_handle,
        log_file_name_for, one_line,
    },
    autostart::{TASK_NAME, install_arguments, uninstall_arguments},
    bootstrap::Bootstrap,
    capture_window_dialog::CaptureWindowDialogState,
    cli::{AppCommand, parse_args},
    config_paths::ConfigPaths,
    converters::{DEFAULT_TAIL_TRUNCATE_MAX, index_plus_one, tail_truncate},
    create_rule_dialog::{CreateRuleDialogState, default_name},
    desktop_map::{MapBox, compute_layout, measure_width, overlaps_any},
    diagnose_mode::{ex_style_notes, format_diagnose_block},
    gui_window::{
        delete_rule, move_rule, open_windows_hint, open_windows_status, replace_rule, rules_status,
        selected_window_caption, toggle_rule_enabled,
    },
    open_window_row::{self, OpenWindowRow, file_name_of_path, file_stem_of_path, process_name},
    rule_editor_dialog::{BleedChoice, RuleEditorDialogState, parse_int_list},
    rule_row::RuleRow,
    tray_host::{
        format_config_error_balloon, format_revert_balloon, format_tooltip, truncate_chars,
    },
    tray_icon,
};
use monselect_core::{
    engine::{ApplyEntry, ApplyResult, Cancellation, Delay},
    monitors::{MonitorId, MonitorInfo, MonitorSystem},
    rules::{self, MatchCriteria, MonitorAlias, Rule, RulePlacement, RuleSet},
    win32::{Rect, ShowCommand, ex_style},
    windows::{
        Result as WinResult, StyleStore, WindowDescriber, WindowInfo, WindowState, WindowSystem,
    },
};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tempfile::TempDir;

fn temp_test_dir() -> TempDir {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("target")
        .join("test-data");
    fs::create_dir_all(&base).unwrap();
    tempfile::Builder::new()
        .prefix("monselect-app-test-")
        .tempdir_in(base)
        .unwrap()
}

struct NoopDelay;
impl Delay for NoopDelay {
    fn wait(&self, _milliseconds: i32, _cancel: &Cancellation) {}
}

#[derive(Default)]
struct FakeMonitorSys {
    monitors: Mutex<Vec<MonitorInfo>>,
}

impl FakeMonitorSys {
    fn new(monitors: Vec<MonitorInfo>) -> Self {
        Self {
            monitors: Mutex::new(monitors),
        }
    }
}

impl MonitorSystem for FakeMonitorSys {
    fn get_monitors(&self) -> Vec<MonitorInfo> {
        self.monitors.lock().unwrap().clone()
    }

    fn get_monitor_for_rect(&self, rect: Rect) -> Option<MonitorInfo> {
        let monitors = self.monitors.lock().unwrap();
        monitors
            .iter()
            .find(|m| m.bounds.contains_centre(rect))
            .cloned()
            .or_else(|| monitors.first().cloned())
    }
}

#[derive(Default)]
struct FakeWinSys {
    windows: Mutex<HashMap<isize, WindowInfo>>,
    visible_bounds: Mutex<HashMap<isize, Rect>>,
    insets: Mutex<HashMap<isize, i32>>,
}

impl FakeWinSys {
    fn insert(&self, info: WindowInfo, visible: Rect, inset: i32) {
        let h = info.handle;
        self.windows.lock().unwrap().insert(h, info);
        self.visible_bounds.lock().unwrap().insert(h, visible);
        self.insets.lock().unwrap().insert(h, inset);
    }
}

impl WindowSystem for FakeWinSys {
    fn process_id_of(&self, h: isize) -> u32 {
        self.windows
            .lock()
            .unwrap()
            .get(&h)
            .map_or(0, |w| w.process_id)
    }
    fn start_ticks_of(&self, _: u32) -> i64 {
        100
    }
    fn is_window(&self, handle: isize) -> bool {
        self.windows.lock().unwrap().contains_key(&handle)
    }

    fn is_visible(&self, handle: isize) -> bool {
        self.windows
            .lock()
            .unwrap()
            .get(&handle)
            .is_some_and(|w| w.is_visible)
    }

    fn get_bounds(&self, handle: isize) -> Rect {
        self.windows
            .lock()
            .unwrap()
            .get(&handle)
            .map(|w| w.bounds)
            .unwrap_or_default()
    }

    fn get_visible_bounds(&self, handle: isize) -> Rect {
        self.visible_bounds
            .lock()
            .unwrap()
            .get(&handle)
            .copied()
            .unwrap_or_else(|| self.get_bounds(handle))
    }

    fn set_square_corners(&self, _handle: isize) {}
    fn get_style(&self, _handle: isize) -> u32 {
        0
    }
    fn get_ex_style(&self, _handle: isize) -> u32 {
        0
    }
    fn has_owner(&self, _handle: isize) -> bool {
        false
    }
    fn set_style(&self, _handle: isize, _style: u32) -> WinResult<()> {
        Ok(())
    }
    fn apply_frame_change(&self, _handle: isize) -> WinResult<()> {
        Ok(())
    }
    fn set_placement(&self, _handle: isize, _show: ShowCommand, _position: Rect) -> WinResult<()> {
        Ok(())
    }
    fn show(&self, _handle: isize, _show: ShowCommand) -> WinResult<()> {
        Ok(())
    }
    fn measure_content_inset(&self, handle: isize) -> i32 {
        self.insets
            .lock()
            .unwrap()
            .get(&handle)
            .copied()
            .unwrap_or(0)
    }
}

#[test]
fn config_open_failure_warning_explains_elevation_and_includes_full_path() {
    let path = Path::new(r"C:\Users\Usuario de prueba\AppData\Roaming\MonSelect\rules.yaml");
    assert_eq!(
        format!(
            "No se pudo abrir la configuración sin elevación. Abrí este archivo manualmente: {}",
            path.display()
        ),
        crate::config_opener::open_failure_message(path)
    );
}

#[test]
fn daily_log_refuses_a_symlink_target() {
    let dir = tempfile::tempdir().unwrap();
    let original = dir.path().join("original");
    fs::write(&original, "intacto").unwrap();
    let log = ApplyLogFile::new(dir.path(), 7);
    let at = SystemTime::now();
    let link = log.path_for(at);
    if let Err(e) = std::os::windows::fs::symlink_file(&original, &link) {
        eprintln!("Se omite la prueba: no se pudo crear el enlace simbólico: {e}");
        return;
    }
    monselect_core::safe_file::append_line(&link, "nuevo").unwrap_err();
    log.write_note("nuevo");
    assert_eq!("intacto", fs::read_to_string(original).unwrap());
}

#[test]
fn daily_log_refuses_a_hardlink_target() {
    let dir = tempfile::tempdir().unwrap();
    let original = dir.path().join("original");
    fs::write(&original, "intacto").unwrap();
    let log = ApplyLogFile::new(dir.path(), 7);
    let link = log.path_for(SystemTime::now());
    fs::hard_link(&original, &link).unwrap();
    assert!(monselect_core::safe_file::append_line(&link, "nuevo").is_err());
    log.write_note("nuevo");
    assert_eq!("intacto", fs::read_to_string(original).unwrap());
}

impl WindowDescriber for FakeWinSys {
    fn describe(&self, handle: isize) -> WinResult<Option<WindowInfo>> {
        Ok(self.windows.lock().unwrap().get(&handle).cloned())
    }

    fn start_ticks_of(&self, _pid: u32) -> i64 {
        100
    }

    fn measure_content_inset(&self, handle: isize) -> i32 {
        WindowSystem::measure_content_inset(self, handle)
    }
}

fn sample_monitor(id: &str, gdi: &str, bounds: Rect, is_primary: bool) -> MonitorInfo {
    MonitorInfo {
        id: MonitorId(id.to_owned()),
        gdi_name: gdi.to_owned(),
        bounds,
        work_area: bounds,
        is_primary,
    }
}

fn sample_window(
    handle: isize,
    title: &str,
    exe: Option<&str>,
    class: &str,
    cmd: Option<&str>,
    bounds: Rect,
    state: WindowState,
) -> WindowInfo {
    WindowInfo {
        handle,
        process_id: 0,
        exe_path: exe.map(str::to_owned),
        command_line: cmd.map(str::to_owned),
        class_name: class.to_owned(),
        title: title.to_owned(),
        aumid: None,
        bounds,
        current_state: state,
        is_visible: true,
        is_application_window: true,
    }
}

#[test]
fn cli_parses_all_supported_commands_and_precedence() {
    assert_eq!(
        AppCommand::Resident { open_gui: false },
        parse_args(Vec::<&str>::new())
    );
    assert_eq!(
        AppCommand::Resident { open_gui: true },
        parse_args(["--gui"])
    );
    assert_eq!(AppCommand::ApplyNow, parse_args(["--apply-now"]));
    assert_eq!(AppCommand::Diagnose, parse_args(["--diagnose"]));
    assert_eq!(
        AppCommand::InstallAutostart,
        parse_args(["--install-autostart"])
    );
    assert_eq!(
        AppCommand::UninstallAutostart,
        parse_args(["--uninstall-autostart"])
    );
    // Respeta la precedencia exacta de Program.cs.
    assert_eq!(
        AppCommand::InstallAutostart,
        parse_args(["--gui", "--diagnose", "--install-autostart"])
    );
    assert_eq!(
        AppCommand::UninstallAutostart,
        parse_args(["--apply-now", "--uninstall-autostart"])
    );
    assert_eq!(
        AppCommand::ApplyNow,
        parse_args(["--diagnose", "--apply-now"])
    );
}

#[test]
fn autostart_builds_exact_schtasks_arguments() {
    assert_eq!("MonSelect", TASK_NAME);
    let exe = Path::new(r"C:\Program Files\MonSelect\MonSelect.App.exe");
    assert_eq!(
        r#"/Create /TN MonSelect /TR "\"C:\Program Files\MonSelect\MonSelect.App.exe\"" /SC ONLOGON /RL HIGHEST /F"#,
        install_arguments(exe)
    );
    assert_eq!("/Delete /TN MonSelect /F", uninstall_arguments());
}

#[test]
fn config_paths_resolves_standard_files_under_root() {
    let paths = ConfigPaths::new(r"C:\Users\Test\AppData\Roaming\MonSelect");
    assert_eq!(
        Path::new(r"C:\Users\Test\AppData\Roaming\MonSelect\rules.yaml"),
        paths.rules()
    );
    assert_eq!(
        Path::new(r"C:\Users\Test\AppData\Roaming\MonSelect\borderless.json"),
        paths.borderless()
    );
    assert_eq!(
        Path::new(r"C:\Users\Test\AppData\Roaming\MonSelect\logs"),
        paths.log_directory()
    );
}

#[test]
fn index_plus_one_and_tail_truncate_match_csharp_converters() {
    assert_eq!("1", index_plus_one(0));
    assert_eq!("4", index_plus_one(3));

    assert_eq!("", tail_truncate("", DEFAULT_TAIL_TRUNCATE_MAX));
    assert_eq!(
        r"C:\Windows\explorer.exe",
        tail_truncate(r"C:\Windows\explorer.exe", DEFAULT_TAIL_TRUNCATE_MAX)
    );

    let long_path = r"C:\Users\KnuPwns\AppData\Local\Discord\app-1.0.9256\Discord.exe";
    let truncated = tail_truncate(long_path, 40);
    assert_eq!(40, truncated.chars().count());
    assert!(truncated.starts_with('…'));
    assert!(truncated.ends_with(r"Discord\app-1.0.9256\Discord.exe"));

    // Caracteres en español multibyte no parten codepoints ni hacen panic.
    let spanish = "Configuración de sesión remota con acentos áéíóúñ";
    let short_spanish = tail_truncate(spanish, 20);
    assert_eq!(20, short_spanish.chars().count());
    assert!(short_spanish.starts_with('…'));
    assert!(short_spanish.ends_with("acentos áéíóúñ"));
}

#[test]
fn apply_log_formats_entries_notes_and_prunes_old_files() {
    assert_eq!("0x1A2B3C", hex_handle(0x1a2b3c));
    assert_eq!(
        "Instalar aplicacion linea 2 col 3",
        one_line("Instalar\taplicacion\rlinea 2\ncol 3")
    );

    let at = UNIX_EPOCH + Duration::from_secs(1_766_677_549) + Duration::from_nanos(123_456_700);
    let iso = format_iso8601_roundtrip(at);
    assert_eq!(33, iso.len());
    assert!(iso.contains('T'));
    assert!(iso.contains(".1234567"));

    let entry = ApplyEntry {
        at,
        handle: 0x204A,
        title: "Título\tcon\nsaltos".to_owned(),
        rule_name: Some("Discord".to_owned()),
        result: ApplyResult::Applied,
        attempts: 2,
        detail: Some(r"\\.\DISPLAY3 Normal".to_owned()),
    };
    let line = format_entry_line(&entry);
    let cols: Vec<&str> = line.split('\t').collect();
    assert_eq!(7, cols.len());
    assert_eq!("Applied", cols[1]);
    assert_eq!("Discord", cols[2]);
    assert_eq!("2", cols[3]);
    assert_eq!("0x204A", cols[4]);
    assert_eq!("Título con saltos", cols[5]);
    assert_eq!(r"\\.\DISPLAY3 Normal", cols[6]);

    let note = format_note_line(at, "monitor 'display3': path actualizado");
    let note_cols: Vec<&str> = note.split('\t').collect();
    assert_eq!(7, note_cols.len());
    assert_eq!("Note", note_cols[1]);
    assert_eq!("-", note_cols[2]);
    assert_eq!("0", note_cols[3]);
    assert_eq!("-", note_cols[4]);
    assert_eq!("", note_cols[5]);
    assert_eq!("monitor 'display3': path actualizado", note_cols[6]);

    let dir = temp_test_dir();
    let log_dir = dir.path().join("logs");
    let log_file = ApplyLogFile::new(&log_dir, 7);
    log_file.write(&entry);
    log_file.write_note("nota de prueba");

    let written_path = log_file.path_for(at);
    assert!(written_path.exists());
    let file_name = log_file_name_for(at);
    assert!(file_name.starts_with("monselect-") && file_name.ends_with(".log"));

    // Prune elimina logs cuya fecha de modificación sea anterior al umbral.
    let stale_log = log_dir.join("monselect-2020-01-01.log");
    fs::write(&stale_log, "viejo\r\n").unwrap();
    let future_now = SystemTime::now() + Duration::from_secs(10 * 86_400);
    log_file.prune_at(future_now);
    assert!(!stale_log.exists());
}

#[test]
fn diagnose_mode_formats_window_dump_and_exstyle_flags() {
    assert_eq!("", ex_style_notes(0));
    assert_eq!(" (TOOLWINDOW)", ex_style_notes(ex_style::TOOL_WINDOW));
    assert_eq!(" (APPWINDOW)", ex_style_notes(ex_style::APP_WINDOW));
    assert_eq!(
        " (TOOLWINDOW|APPWINDOW)",
        ex_style_notes(ex_style::TOOL_WINDOW | ex_style::APP_WINDOW)
    );

    let mut info = sample_window(
        0x100A,
        "",
        None,
        "AuxPopupClass",
        None,
        Rect::new(10, 20, 310, 220),
        WindowState::Normal,
    );
    info.is_visible = true;
    info.is_application_window = false;

    let dump = format_diagnose_block(&info, true, ex_style::TOOL_WINDOW);
    assert!(dump.contains("hwnd    : 0x100A\n"));
    assert!(dump.contains("title   : <sin titulo>\n"));
    assert!(dump.contains("exe     : <sin acceso>\n"));
    assert!(dump.contains("cmdline : <sin acceso>\n"));
    assert!(dump.contains("visible : si   dueno: SI   exstyle: 0x00000080 (TOOLWINDOW)\n"));
    assert!(dump.contains("motor   : LA DESCARTA — es auxiliar, no una ventana de aplicacion\n"));
}

#[test]
fn open_window_row_builder_filters_sorts_and_maps_fields() {
    let fake_win = FakeWinSys::default();
    let w1 = sample_window(
        1,
        "WhatsApp",
        Some(r"C:\Program Files\WindowsApps\WhatsApp.Root.exe"),
        "WinUIDesktopWin32WindowClass",
        Some(r#""C:\Program Files\WindowsApps\WhatsApp.Root.exe""#),
        Rect::new(1920, 0, 3000, 944),
        WindowState::Normal,
    );
    let w2 = sample_window(
        2,
        "Amigos - Discord",
        None,
        "Chrome_WidgetWin_1",
        None,
        Rect::new(0, 0, 1920, 1080),
        WindowState::Maximized,
    );
    let w_empty_title = sample_window(
        3,
        "",
        Some(r"C:\Windows\explorer.exe"),
        "WorkerW",
        None,
        Rect::new(0, 0, 100, 100),
        WindowState::Normal,
    );

    fake_win.insert(w1, Rect::new(1927, 0, 2993, 937), 0);
    fake_win.insert(w2, Rect::new(0, 0, 1920, 1080), 0);
    fake_win.insert(w_empty_title, Rect::new(0, 0, 100, 100), 0);

    let m_primary = sample_monitor(
        "PATH_PRIMARY",
        r"\\.\DISPLAY1",
        Rect::new(0, 0, 1920, 1080),
        true,
    );
    let m_right = sample_monitor(
        "PATH_RIGHT",
        r"\\.\DISPLAY3",
        Rect::new(1920, 0, 3000, 1920),
        false,
    );
    let fake_mon = FakeMonitorSys::new(vec![m_primary, m_right]);

    let discord_rule = Rule::new(
        "Discord",
        MatchCriteria {
            class_name: Some("Chrome_WidgetWin_1".to_owned()),
            ..Default::default()
        },
        RulePlacement {
            monitor_aliases: vec!["primary".to_owned()],
            state: WindowState::Maximized,
            rect: None,
        },
    );
    let set = RuleSet {
        version: 2,
        monitors: vec![(
            "primary".to_owned(),
            MonitorAlias {
                path: "PATH_PRIMARY".to_owned(),
                label: "DISPLAY1 1920x1080 (principal)".to_owned(),
            },
        )],
        rules: vec![discord_rule],
    };

    let rows = open_window_row::build_from([1, 2, 3, 99], &fake_win, &fake_win, &fake_mon, &set);
    assert_eq!(2, rows.len());
    // Ordenado alfabéticamente por título (Amigos - Discord antes que WhatsApp).
    assert_eq!("Amigos - Discord", rows[0].title);
    assert_eq!("(sin acceso)", rows[0].exe_path);
    assert_eq!("(sin acceso)", rows[0].command_line);
    assert_eq!("primary", rows[0].monitor_label);
    assert_eq!("Maximized", rows[0].state_label);
    assert_eq!("Discord", rows[0].matched_rule);
    assert_eq!(
        "Amigos - Discord —  — primary — Maximized",
        rows[0].accessible_name()
    );
    assert_eq!("Amigos - Discord en primary", rows[0].map_accessible_name());

    assert_eq!("WhatsApp", rows[1].title);
    assert_eq!("WhatsApp.Root", rows[1].process);
    // El segundo monitor no tiene alias en el RuleSet, así que usa gdi_name.
    assert_eq!(r"\\.\DISPLAY3", rows[1].monitor_label);
    assert_eq!(Rect::new(1927, 0, 2993, 937), rows[1].visible_bounds);

    assert_eq!(
        "rustdesk.exe",
        file_name_of_path(r"C:\Program Files\RustDesk\rustdesk.exe")
    );
    assert_eq!(
        "rustdesk",
        file_stem_of_path(r"C:\Program Files\RustDesk\rustdesk.exe")
    );
}

#[test]
fn rule_row_builds_summary_destination_and_live_match_counts() {
    let rule = Rule::new(
        "RustDesk sesion remota",
        MatchCriteria {
            exe: Some(r"C:\Program Files\RustDesk\rustdesk.exe".to_owned()),
            command_line: Some("--connect".to_owned()),
            class_name: Some("RustdeskMultiWindow".to_owned()),
            title: None,
            aumid: None,
        },
        RulePlacement {
            monitor_aliases: vec!["display3".to_owned(), "display4".to_owned()],
            state: WindowState::Borderless,
            rect: None,
        },
    );

    let row_zero = RuleRow::from(rule.clone(), Some(&[]));
    assert_eq!(
        "exe: rustdesk.exe  ·  class: RustdeskMultiWindow  ·  cmdline: --connect",
        row_zero.match_summary
    );
    assert_eq!("display3 → display4", row_zero.destination);
    assert_eq!("Borderless", row_zero.state_label);
    assert_eq!(0, row_zero.match_count);
    assert_eq!("0 — no matchea ninguna", row_zero.match_count_label());
    assert_eq!(
        format!(
            "Regla 2: {} — display3 → display4 — Borderless — 0 — no matchea ninguna",
            row_zero.rule.name
        ),
        row_zero.accessible_name(2)
    );

    let matching_win = sample_window(
        10,
        "Remoto",
        Some(r"C:\Program Files\RustDesk\rustdesk.exe"),
        "RustdeskMultiWindow",
        Some(r#""C:\Program Files\RustDesk\rustdesk.exe" --connect 123"#),
        Rect::new(0, 0, 1920, 1080),
        WindowState::Borderless,
    );
    let row_one = RuleRow::from(rule, Some(&[matching_win]));
    assert_eq!(1, row_one.match_count);
    assert_eq!("1", row_one.match_count_label());
    assert_eq!(
        format!(
            "Regla 1: {} — display3 → display4 — Borderless — 1",
            row_one.rule.name
        ),
        row_one.accessible_name(1)
    );
}

#[test]
fn desktop_map_scales_monitors_suppresses_overlapping_labels_and_orders_windows() {
    let m1 = sample_monitor("P1", r"\\.\DISPLAY1", Rect::new(-1920, 0, 0, 1080), false);
    let m2 = sample_monitor("P2", r"\\.\DISPLAY2", Rect::new(0, 0, 1920, 1080), true);
    let set = RuleSet {
        version: 2,
        monitors: vec![
            (
                "display1".to_owned(),
                MonitorAlias {
                    path: "P1".to_owned(),
                    label: "DISPLAY1".to_owned(),
                },
            ),
            (
                "primary".to_owned(),
                MonitorAlias {
                    path: "P2".to_owned(),
                    label: "DISPLAY2".to_owned(),
                },
            ),
        ],
        rules: Vec::new(),
    };

    let big_info = sample_window(
        1,
        "Ventana Grande",
        None,
        "C",
        None,
        Rect::new(0, 0, 1920, 1080),
        WindowState::Normal,
    );
    let small_overlap_info = sample_window(
        2,
        "Ventana Chica En Mismo Origen",
        None,
        "C",
        None,
        Rect::new(0, 0, 800, 600),
        WindowState::Normal,
    );
    let rows = vec![
        OpenWindowRow {
            handle: 1,
            title: "Ventana Grande".to_owned(),
            process: "app".to_owned(),
            exe_path: "app.exe".to_owned(),
            class_name: "C".to_owned(),
            command_line: "app.exe".to_owned(),
            monitor_label: "primary".to_owned(),
            state_label: "Normal".to_owned(),
            matched_rule: String::new(),
            visible_bounds: big_info.bounds,
            info: big_info,
        },
        OpenWindowRow {
            handle: 2,
            title: "Ventana Chica En Mismo Origen".to_owned(),
            process: "app".to_owned(),
            exe_path: "app.exe".to_owned(),
            class_name: "C".to_owned(),
            command_line: "app.exe".to_owned(),
            monitor_label: "primary".to_owned(),
            state_label: "Normal".to_owned(),
            matched_rule: "ReglaChica".to_owned(),
            visible_bounds: small_overlap_info.bounds,
            info: small_overlap_info,
        },
    ];

    let layout = compute_layout(900.0, 420.0, &[m1, m2], &rows, &set, Some(1));
    assert_eq!(2, layout.monitor_boxes.len());
    assert_eq!(2, layout.monitor_chips.len());
    assert_eq!("display1  1920×1080", layout.monitor_chips[0].text);
    assert_eq!("primary  1920×1080  ppal.", layout.monitor_chips[1].text);

    // En orden de dibujo (pass 2): la grande va primero (atrás), pero como 1 está
    // seleccionada y es más grande que 2, 1 queda atrás de 2 por área.
    assert_eq!(2, layout.windows.len());
    // La seleccionada (1) reclamó etiqueta primero en pass 1, y como 2 tiene el
    // mismo top-left, su etiqueta se superpone y queda suprimida.
    let win1 = layout.windows.iter().find(|w| w.handle == 1).unwrap();
    let win2 = layout.windows.iter().find(|w| w.handle == 2).unwrap();
    assert!(win1.show_label);
    assert!(!win2.show_label);

    assert!(measure_width("Hola") > 0.0);
    assert!(overlaps_any(
        &[MapBox {
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h: 20.0
        }],
        MapBox {
            x: 5.0,
            y: 0.0,
            w: 80.0,
            h: 20.0
        }
    ));
}

#[test]
fn dialogs_and_gui_helpers_preserve_validation_and_spanish_messages() {
    let win_info = sample_window(
        42,
        "Google Chat - Mozilla Firefox",
        Some(r"C:\Program Files\Mozilla Firefox\firefox.exe"),
        "MozillaWindowClass",
        Some(r#""C:\Program Files\Mozilla Firefox\firefox.exe" -P work"#),
        Rect::new(100, 100, 1100, 800),
        WindowState::Normal,
    );
    let row = OpenWindowRow {
        handle: 42,
        title: win_info.title.clone(),
        process: process_name(&win_info),
        exe_path: win_info.exe_path.clone().unwrap(),
        class_name: win_info.class_name.clone(),
        command_line: win_info.command_line.clone().unwrap(),
        monitor_label: "primary".to_owned(),
        state_label: "Normal".to_owned(),
        matched_rule: String::new(),
        visible_bounds: Rect::new(107, 100, 1093, 793),
        info: win_info.clone(),
    };

    assert_eq!("firefox", default_name(&row));
    assert_eq!("3 ventana(s) visible(s).", open_windows_status(3));
    assert_eq!(
        "Seleccioná una ventana, arriba en la tabla o en el mapa.",
        open_windows_hint(None)
    );
    assert_eq!("Lista para capturar.", open_windows_hint(Some(&row)));
    assert_eq!(
        "Google Chat - Mozilla Firefox   ·   firefox   ·   primary   ·   Normal",
        selected_window_caption(Some(&row))
    );

    let mon = sample_monitor(
        "PATH_PRIMARY",
        r"\\.\DISPLAY1",
        Rect::new(0, 0, 1920, 1080),
        true,
    );
    let mut create_dlg = CreateRuleDialogState::new(
        row.clone(),
        mon.clone(),
        "primary".to_owned(),
        true,
        true,
        1,
    );
    assert_eq!("Google", create_dlg.title_box);
    assert_eq!("-P work", create_dlg.cmdline_box);
    assert!(create_dlg.result.is_some());
    assert!(create_dlg.yaml_preview.contains("name: \"firefox\""));
    assert!(create_dlg.yaml_preview.contains("bleed: 1"));

    // CaptureWindowDialogState refresh_with
    let mut cap_state = CaptureWindowDialogState {
        handle: 42,
        title: row.title.clone(),
        instruction_text: String::new(),
        live_status_text: String::new(),
        confirm_enabled: false,
        stopped: false,
        rows: Vec::new(),
        last_refresh: std::time::Instant::now(),
    };
    cap_state.refresh_with(true, vec![row.clone()]);
    assert!(cap_state.confirm_enabled);
    assert!(cap_state.live_status_text.contains("Monitor: primary"));
    cap_state.refresh_with(true, Vec::new());
    assert!(!cap_state.confirm_enabled);
    assert!(
        cap_state
            .live_status_text
            .contains("¿se ocultó o minimizó a la bandeja?")
    );
    cap_state.refresh_with(false, Vec::new());
    assert!(cap_state.stopped);
    assert_eq!(
        "La ventana se cerró. Cancelá y elegí otra.",
        cap_state.live_status_text
    );

    // RuleEditorDialogState
    let rule = create_dlg.result.take().unwrap();
    let set = RuleSet {
        version: 2,
        monitors: vec![(
            "primary".to_owned(),
            MonitorAlias {
                path: "PATH_PRIMARY".to_owned(),
                label: "DISPLAY1".to_owned(),
            },
        )],
        rules: vec![rule.clone()],
    };
    let fake_win = FakeWinSys::default();
    fake_win.insert(win_info.clone(), row.visible_bounds, 2);

    let mut editor =
        RuleEditorDialogState::new_with(&rule, &set, std::slice::from_ref(&win_info), &fake_win);
    assert!(editor.save_enabled());
    assert_eq!(1, editor.matches_count);
    assert!(editor.bleed_measured_text.contains("2px"));

    editor.bleed_choice = BleedChoice::Fixed;
    editor.bleed_fixed_box = "abc".to_owned();
    editor.update_preview_with(&set, &[win_info], &fake_win);
    assert!(!editor.save_enabled());
    assert_eq!(
        "# corregí lo de arriba antes de guardar",
        editor.yaml_preview
    );

    let mut parse_errors = Vec::new();
    assert_eq!(
        Some(vec![0, 150, 400]),
        parse_int_list("0, 150, 400", "reintentos", &mut parse_errors)
    );
    assert!(parse_errors.is_empty());
    assert_eq!(
        None,
        parse_int_list("0, malo", "reintentos", &mut parse_errors)
    );
    assert_eq!(1, parse_errors.len());

    // Cada tipo de diálogo bloquea acciones y otro intento de apertura conserva la edición.
    use crate::gui_window::ActiveDialog;
    let mut active = ActiveDialog::None;
    assert!(active.allows_main_actions());
    assert!(active.try_open(ActiveDialog::EditRule(editor)));
    assert!(!active.allows_main_actions());
    assert!(!active.try_open(ActiveDialog::Capture(cap_state)));
    let ActiveDialog::EditRule(editor) = active else {
        panic!("Se perdió el editor activo");
    };
    assert_eq!("abc", editor.bleed_fixed_box);
    assert!(!ActiveDialog::CreateRule(create_dlg).allows_main_actions());
    let capture = CaptureWindowDialogState {
        handle: 42,
        title: String::new(),
        instruction_text: String::new(),
        live_status_text: String::new(),
        confirm_enabled: false,
        stopped: false,
        rows: Vec::new(),
        last_refresh: std::time::Instant::now(),
    };
    assert!(!ActiveDialog::Capture(capture).allows_main_actions());

    // Mutaciones de lista de reglas en GuiWindow
    let r2 = Rule::new(
        "Segunda",
        MatchCriteria::default(),
        RulePlacement {
            monitor_aliases: vec!["primary".to_owned()],
            state: WindowState::Normal,
            rect: None,
        },
    );
    let two_set = RuleSet {
        version: 2,
        monitors: set.monitors.clone(),
        rules: vec![rule.clone(), r2.clone()],
    };
    assert_eq!(
        "2 regla(s), 2 habilitada(s). El orden de arriba hacia abajo es la prioridad.",
        rules_status(&two_set.rules)
    );
    let moved = move_rule(&two_set, "Segunda", -1).unwrap();
    assert_eq!("Segunda", moved.rules[0].name);
    let toggled = toggle_rule_enabled(&moved, "Segunda").unwrap();
    assert!(!toggled.rules[0].enabled);
    let (replaced, found) = replace_rule(&toggled, "Segunda", r2);
    assert!(found && replaced.is_some());
    let deleted = delete_rule(&toggled, "Segunda").unwrap();
    assert_eq!(1, deleted.rules.len());
}

#[test]
fn tray_tooltip_balloon_and_icon_pixels_match_spec() {
    assert_eq!("MonSelect — 1 regla cargada", format_tooltip(1, None));
    assert_eq!("MonSelect — 4 reglas cargadas", format_tooltip(4, None));
    assert_eq!(
        "MonSelect — error de config",
        format_tooltip(4, Some("error"))
    );
    assert_eq!("12345", truncate_chars("123456789", 5));

    let long_err = "x".repeat(300);
    let (title, body) = format_config_error_balloon(&long_err);
    assert_eq!("rules.yaml tiene un problema", title);
    assert_eq!(250, body.chars().count());

    assert_eq!(
        (
            "MonSelect",
            "No había ninguna ventana borderless para revertir.".to_owned()
        ),
        format_revert_balloon(0)
    );
    assert_eq!(
        (
            "MonSelect",
            "Se restauró la barra de título en 2 ventana(s).".to_owned()
        ),
        format_revert_balloon(2)
    );

    let rgba = tray_icon::rgba_16x16();
    assert_eq!(16 * 16 * 4, rgba.len());
    // El centro de la pantalla (x=6, y=5) usa el color de acento #E8A33D.
    let center_idx = (5 * 16 + 6) * 4;
    assert_eq!([232, 163, 61, 255], rgba[center_idx..center_idx + 4]);
}

#[test]
fn bootstrap_seeds_heals_migrates_and_preserves_rules_on_invalid_yaml() {
    let dir = temp_test_dir();
    let paths = ConfigPaths::new(dir.path());

    let live_path =
        r"\\?\DISPLAY#DELA1B2#5&new_adapter&0&UID4352#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}";
    let stale_path =
        r"\\?\DISPLAY#DELA1B2#5&old_adapter&0&UID4352#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}";
    let m1 = sample_monitor(
        live_path,
        r"\\.\DISPLAY2",
        Rect::new(1920, 0, 3840, 1080),
        true,
    );

    let mon_sys: Arc<dyn MonitorSystem> = Arc::new(FakeMonitorSys::new(vec![m1]));
    let win_sys = Arc::new(FakeWinSys::default());
    let styles = Arc::new(Mutex::new(StyleStore::new(paths.borderless())));
    let boot = Bootstrap::with_dependencies(
        paths.clone(),
        mon_sys,
        win_sys.clone(),
        styles,
        win_sys,
        Arc::new(NoopDelay),
    );

    // 1. Seed inicial cuando rules.yaml no existe.
    boot.ensure_config_exists();
    assert!(paths.rules().exists());
    let seeded_text = fs::read_to_string(paths.rules()).unwrap();
    assert!(seeded_text.contains("primary:"));
    assert!(seeded_text.contains(live_path));

    // 2. Escribir un archivo v1 con monitor path viejo y rect en espacio de escritorio.
    let v1_set = RuleSet {
        version: 1,
        monitors: vec![(
            "primary".to_owned(),
            MonitorAlias {
                path: stale_path.to_owned(),
                label: "DISPLAY1 1920x1080 (principal)".to_owned(),
            },
        )],
        rules: vec![Rule::new(
            "App",
            MatchCriteria {
                class_name: Some("AppClass".to_owned()),
                ..Default::default()
            },
            RulePlacement {
                monitor_aliases: vec!["primary".to_owned()],
                state: WindowState::Normal,
                rect: Some(Rect::new(2020, 50, 3020, 850)),
            },
        )],
    };
    rules::save(&paths.rules(), &v1_set).unwrap();

    boot.reload_config();
    assert!(boot.last_config_error().is_none());
    let loaded = boot.current_rule_set();
    assert_eq!(2, loaded.version);
    assert_eq!(live_path, loaded.monitors[0].1.path);
    assert_eq!(
        Some(Rect::new(100, 50, 1100, 850)),
        loaded.rules[0].place.rect
    );

    // 3. Si rules.yaml se corrompe, se preserva el último RuleSet válido y se expone LastConfigError.
    fs::write(paths.rules(), "rules: [esto: no: es: valido").unwrap();
    boot.reload_config();
    assert!(boot.last_config_error().is_some());
    assert_eq!(1, boot.current_rule_set().rules.len());
    assert_eq!("App", boot.current_rule_set().rules[0].name);
}

#[test]
fn resident_decisions_cover_mutex_csharp_and_gui_modes() {
    use crate::resident_guard::{ResidentDecision, decision, is_csharp_process};
    for gui in [false, true] {
        assert_eq!(ResidentDecision::Start, decision(false, false, gui));
        assert_eq!(
            ResidentDecision::Exit(gui.then_some("MonSelect ya está corriendo.")),
            decision(true, false, gui),
        );
        for held in [false, true] {
            let ResidentDecision::Exit(Some(message)) = decision(held, true, gui) else {
                panic!("El residente C# debe impedir el arranque");
            };
            assert!(message.contains("MonSelect.App.exe"));
        }
    }
    assert!(is_csharp_process("MonSelect.App.exe"));
    assert!(is_csharp_process("MONSELECT.APP.EXE"));
    assert!(!is_csharp_process("monselect-app.exe"));
    assert!(!is_csharp_process("MonSelect.App.exe.backup"));
}

#[test]
fn unread_style_store_is_never_saved_after_lock_is_released() {
    use monselect_core::windows::BorderlessRecord;
    use std::{fs::OpenOptions, os::windows::fs::OpenOptionsExt};
    let dir = temp_test_dir();
    let path = dir.path().join("borderless.json");
    let original = r#"[{"Handle":1,"ProcessId":2,"ProcessStartTicks":3,"OriginalStyle":4}]"#;
    fs::write(&path, original).unwrap();
    let locked = OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&path)
        .unwrap();
    let (mut store, error) = crate::bootstrap::load_styles_with_retry(&path);
    assert!(error.unwrap().contains("No se guardará"));
    let boot = Bootstrap::with_paths(ConfigPaths::new(dir.path()));
    let notes = boot.take_notifications();
    assert_eq!(1, notes.len());
    assert!(notes[0].contains("borderless.json"));
    let log_path = boot.log_file().path_for(SystemTime::now());
    assert!(fs::read_to_string(log_path).unwrap().contains(&notes[0]));
    drop(locked);
    store.remember(BorderlessRecord {
        handle: 10,
        process_id: 20,
        process_start_ticks: 30,
        original_style: 40,
    });
    store.save();
    store.forget(10);
    store.save();
    assert_eq!(original, fs::read_to_string(&path).unwrap());
    let (store, error) = crate::bootstrap::load_styles_with_retry(&path);
    assert!(error.is_none());
    assert_eq!(4, store.get(1).unwrap().original_style);

    // El contenido corrupto sigue tolerándose y no bloquea la persistencia.
    fs::write(&path, "corrupto").unwrap();
    let (store, error) = crate::bootstrap::load_styles_with_retry(&path);
    assert!(error.is_none());
    store.save();
    assert_eq!("[]", fs::read_to_string(&path).unwrap());
}

#[test]
fn watcher_errors_are_logged_and_notified_and_shutdown_is_idempotent() {
    let dir = temp_test_dir();
    let paths = ConfigPaths::new(dir.path());
    let win = Arc::new(FakeWinSys::default());
    let boot = Arc::new(Bootstrap::with_dependencies(
        paths.clone(),
        Arc::new(FakeMonitorSys::new(Vec::new())),
        win.clone(),
        Arc::new(Mutex::new(StyleStore::new(paths.borderless()))),
        win,
        Arc::new(NoopDelay),
    ));
    let (tx, rx) = std::sync::mpsc::channel();
    boot.subscribe_config_changed(Arc::new(move || {
        let _ = tx.send(());
    }));
    boot.handle_config_event(Err(notify::Error::generic("fallo simulado")));
    rx.try_recv().unwrap();
    let notes = boot.take_notifications();
    assert_eq!(1, notes.len());
    assert!(notes[0].contains("fallo simulado"));
    assert!(
        fs::read_to_string(boot.log_file().path_for(SystemTime::now()))
            .unwrap()
            .contains(&notes[0])
    );
    assert!(boot.take_notifications().is_empty());
    boot.shutdown();
    boot.shutdown();
    assert!(boot.cancellation().is_cancelled());
    boot.handle_config_event(Err(notify::Error::generic("después del cierre")));
    assert!(boot.take_notifications().is_empty());

    // Una raíz que es un archivo falla antes de crear un watcher nativo.
    let invalid_root = dir.path().join("archivo");
    fs::write(&invalid_root, "no es un directorio").unwrap();
    let boot = Arc::new(Bootstrap::with_paths(ConfigPaths::new(invalid_root)));
    boot.take_notifications();
    boot.watch_config();
    let notes = boot.take_notifications();
    assert_eq!(1, notes.len());
    assert!(notes[0].contains("No se pudo preparar la vigilancia"));
}

#[test]
fn message_boxes_disable_every_window_of_the_thread_and_come_to_front() {
    use windows::Win32::UI::WindowsAndMessaging::{
        MB_ICONQUESTION, MB_SETFOREGROUND, MB_SYSTEMMODAL, MB_TASKMODAL, MB_YESNO,
    };
    let style = crate::gui_window::modal_box_style(MB_YESNO | MB_ICONQUESTION);
    assert_eq!(style.0 & MB_TASKMODAL.0, MB_TASKMODAL.0);
    assert_eq!(style.0 & MB_SETFOREGROUND.0, MB_SETFOREGROUND.0);
    assert_eq!(style.0 & MB_SYSTEMMODAL.0, 0);
    assert_eq!(style.0 & MB_YESNO.0, MB_YESNO.0);
}
