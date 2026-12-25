use crate::support::*;

#[test]
fn matches_on_exe_and_class_by_default() {
    let r = capture(
        &normal(),
        right().bounds,
        right().bounds,
        "benq",
        "RustDesk",
        CaptureOptions::default(),
    );
    assert_eq!(
        Some(r"C:\Program Files\RustDesk\rustdesk.exe"),
        r.criteria.exe.as_deref()
    );
    assert_eq!(
        Some("RustdeskMultiWindow"),
        r.criteria.class_name.as_deref()
    );
    assert!(r.criteria.command_line.is_none());
    assert!(r.criteria.title.is_none());
}

#[test]
fn command_line_captures_only_the_arguments_not_the_quoted_exe_when_asked() {
    let r = cap(CaptureOptions {
        include_command_line: true,
        ..Default::default()
    });
    assert_eq!(
        Some("--connect 123456789"),
        r.criteria.command_line.as_deref()
    );
}

#[test]
fn a_process_launched_with_no_arguments_gets_no_command_line_criterion() {
    let w = WindowInfo {
        command_line: Some(r#""C:\Program Files\JDownloader\JDownloader2.exe" "#.into()),
        ..normal()
    };
    let r = capture(
        &w,
        right().bounds,
        right().bounds,
        "benq",
        "n",
        CaptureOptions {
            include_command_line: true,
            ..Default::default()
        },
    );
    assert!(r.criteria.command_line.is_none());
}

#[test]
fn a_command_line_override_is_used_verbatim_instead_of_the_derived_arguments() {
    let r = cap(CaptureOptions {
        include_command_line: true,
        command_line_arguments: Some("--headless".into()),
        ..Default::default()
    });
    assert_eq!(Some("--headless"), r.criteria.command_line.as_deref());
}

#[test]
fn derives_an_unanchored_regex_from_the_stable_part_of_the_title_when_no_override_is_given() {
    let w = WindowInfo {
        title: "JDownloader 2 - ¡Actualizaciones Disponibles!".into(),
        ..normal()
    };
    let r = capture(
        &w,
        right().bounds,
        right().bounds,
        "benq",
        "n",
        CaptureOptions {
            include_title: true,
            ..Default::default()
        },
    );
    let t = r.criteria.title.unwrap();
    assert_eq!("JDownloader", t);
    assert_eq!(default_title_regex(&w.title), t);
    let re = regex::Regex::new(&t).unwrap();
    assert!(re.is_match(&w.title));
    assert!(re.is_match("JDownloader 2"));
}

#[test]
fn the_derived_title_regex_only_escapes_regex_metacharacters_not_spaces() {
    let w = WindowInfo {
        title: "Weird [Title] (with) special.chars".into(),
        ..normal()
    };
    let r = capture(
        &w,
        right().bounds,
        right().bounds,
        "benq",
        "n",
        CaptureOptions {
            include_title: true,
            ..Default::default()
        },
    );
    let t = r.criteria.title.unwrap();
    assert_eq!("Weird", t);
    assert!(regex::Regex::new(&t).unwrap().is_match(&w.title));
}

#[test]
fn a_title_with_no_leading_letters_has_no_suggested_default() {
    assert_eq!("", suggested_title_substring("7-Zip File Manager"));
}

#[test]
fn a_title_override_is_used_verbatim_instead_of_the_derived_regex() {
    let r = cap(CaptureOptions {
        include_title: true,
        title_regex: Some("^WK-EJEMPLO-01.*".into()),
        ..Default::default()
    });
    assert_eq!(Some("^WK-EJEMPLO-01.*"), r.criteria.title.as_deref());
}

#[test]
fn the_alias_and_state_are_taken_from_the_window() {
    let r = capture(
        &rustdesk(),
        right().bounds,
        right().bounds,
        "benq",
        "n",
        CaptureOptions::default(),
    );
    assert_eq!(["benq"], r.place.monitor_aliases.as_slice());
    assert_eq!(WindowState::Maximized, r.place.state);
}

#[test]
fn a_normal_window_captures_the_visible_bounds_not_the_outer_bounds() {
    let r = capture(
        &normal(),
        Rect::new(3057, 253, 4486, 857),
        right().bounds,
        "benq",
        "n",
        CaptureOptions::default(),
    );
    assert_eq!(Some(Rect::new(57, 253, 1486, 857)), r.place.rect);
}

#[test]
fn the_captured_rect_is_stored_relative_to_the_monitor_it_was_captured_on() {
    let r = capture(
        &normal(),
        Rect::new(1920, -842, 3000, 102),
        vertical().bounds,
        "vertical",
        "n",
        CaptureOptions::default(),
    );
    assert_eq!(Some(Rect::new(0, 0, 1080, 944)), r.place.rect);
}

#[test]
fn a_rect_captured_on_a_monitor_at_the_desktop_origin_is_unchanged() {
    let r = capture(
        &normal(),
        CURRENT,
        primary().bounds,
        "primary",
        "n",
        CaptureOptions::default(),
    );
    assert_eq!(Some(CURRENT), r.place.rect);
}

#[test]
fn a_squirrel_app_is_captured_with_its_version_segment_wildcarded() {
    let r = exe_capture(DISCORD, false);
    assert_eq!(
        Some(r"/^C:\\Users\\KnuPwns\\AppData\\Local\\Discord\\app-[\d.]+\\Discord\.exe$/"),
        r.criteria.exe.as_deref()
    );
}

#[test]
fn a_captured_squirrel_rule_survives_the_next_update() {
    let r = exe_capture(DISCORD, false);
    for exe in [
        DISCORD.to_owned(),
        DISCORD.replace("1.0.9256", "1.0.9300"),
        DISCORD.replace("1.0.9256", "2.0"),
    ] {
        assert!(exe_matches(&r, &exe));
    }
}

#[test]
fn a_captured_squirrel_rule_does_not_match_another_app() {
    let r = exe_capture(DISCORD, false);
    assert!(!exe_matches(
        &r,
        r"C:\Users\KnuPwns\AppData\Local\Slack\app-4.0.1\slack.exe"
    ));
    assert!(!exe_matches(
        &r,
        r"C:\Users\KnuPwns\AppData\Local\Discord\app-1.0.9256\Update.exe"
    ));
}

#[test]
fn a_store_app_keeps_its_publisher_id_and_wildcards_only_the_version() {
    let r = exe_capture(CLAUDE, false);
    assert_eq!(
        Some(
            r"/^C:\\Program Files\\WindowsApps\\Claude_[\d.]+_x64__pzs8sxrjxfjjc\\app\\claude\.exe$/"
        ),
        r.criteria.exe.as_deref()
    );
    assert!(exe_matches(&r, CLAUDE));
    assert!(exe_matches(
        &r,
        &CLAUDE.replace("1.49585.0.0", "1.50000.1.0")
    ));
}

#[test]
fn a_store_app_from_another_publisher_does_not_match() {
    let r = exe_capture(CLAUDE, false);
    assert!(!exe_matches(
        &r,
        r"C:\Program Files\WindowsApps\Claude_1.49585.0.0_x64__otropublisher\app\claude.exe"
    ));
}

#[test]
fn a_path_with_no_version_segment_is_captured_verbatim() {
    let path = r"C:\Program Files\Google\Chrome\Application\chrome.exe";
    assert_eq!(Some(path), exe_capture(path, false).criteria.exe.as_deref());
}

#[test]
fn the_version_wildcard_can_be_turned_off() {
    assert_eq!(
        Some(DISCORD),
        exe_capture(DISCORD, true).criteria.exe.as_deref()
    );
}

#[test]
fn a_window_whose_exe_could_not_be_read_captures_no_exe_criterion() {
    let w = WindowInfo {
        exe_path: None,
        ..rustdesk()
    };
    let r = capture(
        &w,
        right().bounds,
        right().bounds,
        "benq",
        "n",
        CaptureOptions::default(),
    );
    assert!(r.criteria.exe.is_none());
}

#[test]
fn only_normal_windows_carry_an_explicit_rect() {
    for state in [
        WindowState::Maximized,
        WindowState::Minimized,
        WindowState::Borderless,
    ] {
        let w = WindowInfo {
            current_state: state,
            ..normal()
        };
        let r = capture(
            &w,
            Rect::new(3057, 253, 4486, 857),
            right().bounds,
            "benq",
            "n",
            CaptureOptions::default(),
        );
        assert!(r.place.rect.is_none());
    }
}

#[test]
fn the_rule_name_comes_from_the_caller_not_the_window_title() {
    let r = capture(
        &normal(),
        right().bounds,
        right().bounds,
        "benq",
        "RustDesk EJEMPLO-01",
        CaptureOptions::default(),
    );
    assert_eq!("RustDesk EJEMPLO-01", r.name);
}

#[test]
fn a_captured_rect_is_shrunk_by_the_measured_bleed() {
    let r = capture(
        &normal(),
        Rect::new(1919, -843, 3001, 103),
        vertical().bounds,
        "vertical",
        "n",
        CaptureOptions {
            bleed: 1,
            ..Default::default()
        },
    );
    assert_eq!(Some(Rect::new(0, 0, 1080, 944)), r.place.rect);
}

#[test]
fn the_measured_bleed_is_recorded_explicitly_on_the_rule_not_as_auto() {
    assert_eq!(
        Some(2),
        cap(CaptureOptions {
            bleed: 2,
            ..Default::default()
        })
        .bleed
    );
}

#[test]
fn zero_bleed_does_not_shrink_the_captured_rect() {
    let r = cap(CaptureOptions::default());
    assert_eq!(Some(Rect::new(0, 0, 1920, 1080)), r.place.rect);
    assert_eq!(Some(0), r.bleed);
}

#[test]
fn an_unresolved_monitor_alias_throws_instead_of_writing_a_broken_rule() {
    assert!(
        window_to_rule(
            &normal(),
            right().bounds,
            right().bounds,
            "",
            "n",
            CaptureOptions::default()
        )
        .is_err()
    );
}

fn normal() -> WindowInfo {
    WindowInfo {
        handle: 42,
        process_id: 100,
        current_state: WindowState::Normal,
        ..rustdesk()
    }
}
fn capture(w: &WindowInfo, v: Rect, m: Rect, a: &str, n: &str, o: CaptureOptions) -> Rule {
    window_to_rule(w, v, m, a, n, o).unwrap()
}
fn cap(o: CaptureOptions) -> Rule {
    capture(&normal(), right().bounds, right().bounds, "benq", "n", o)
}
const DISCORD: &str = r"C:\Users\KnuPwns\AppData\Local\Discord\app-1.0.9256\Discord.exe";
const CLAUDE: &str =
    r"C:\Program Files\WindowsApps\Claude_1.49585.0.0_x64__pzs8sxrjxfjjc\app\claude.exe";
fn exe_capture(exe: &str, literal_exe: bool) -> Rule {
    let w = WindowInfo {
        exe_path: Some(exe.into()),
        ..rustdesk()
    };
    capture(
        &w,
        right().bounds,
        right().bounds,
        "benq",
        "n",
        CaptureOptions {
            literal_exe,
            ..Default::default()
        },
    )
}
fn exe_matches(r: &Rule, exe: &str) -> bool {
    matches(
        r,
        &WindowInfo {
            exe_path: Some(exe.into()),
            ..rustdesk()
        },
    )
}
