use crate::support::*;

#[test]
fn an_empty_criteria_matches_anything() {
    assert!(matches(&rule("todo"), &rustdesk()));
}

#[test]
fn exe_paths_compare_case_insensitively_and_normalise_separators() {
    let mut r = rule("exe");
    r.criteria.exe = Some("c:/program files/rustdesk/RUSTDESK.EXE".into());
    assert!(matches(&r, &rustdesk()));
}

#[test]
fn a_different_exe_does_not_match() {
    let mut r = rule("exe");
    r.criteria.exe = Some(r"C:\Windows\notepad.exe".into());
    assert!(!matches(&r, &rustdesk()));
}

#[test]
fn exe_wrapped_in_slashes_is_a_regex() {
    let mut r = rule("discord");
    r.criteria.exe = Some(r"/\\Discord\\app-[\d.]+\\Discord\.exe$/".into());
    assert!(matches(&r, &discord("1.0.9256")));
}

#[test]
fn an_exe_regex_keeps_matching_after_the_app_updates_itself() {
    let mut r = rule("discord");
    r.criteria.exe = Some(r"/\\Discord\\app-[\d.]+\\Discord\.exe$/".into());
    for v in ["1.0.9255", "1.0.9256", "2.1.0"] {
        assert!(matches(&r, &discord(v)));
    }
}

#[test]
fn an_exe_regex_that_does_not_match_rejects_the_window() {
    let mut r = rule("discord");
    r.criteria.exe = Some(r"/\\Slack\\app-[\d.]+\\slack\.exe$/".into());
    assert!(!matches(&r, &discord("1.0.9256")));
}

#[test]
fn an_exe_regex_ignores_case_like_a_plain_exe_path_does() {
    let mut r = rule("discord");
    r.criteria.exe = Some(r"/\\discord\\APP-[\d.]+\\DISCORD\.exe$/".into());
    assert!(matches(&r, &discord("1.0.9256")));
}

#[test]
fn an_invalid_exe_regex_matches_nothing_instead_of_throwing() {
    let mut r = rule("roto");
    r.criteria.exe = Some(r"/\\Discord\\app-([\d.]+/".into());
    assert!(!matches(&r, &discord("1.0.9256")));
}

#[test]
fn an_empty_exe_regex_is_not_a_wildcard() {
    let mut r = rule("vacio");
    r.criteria.exe = Some("//".into());
    assert!(!matches(&r, &discord("1.0.9256")));
}

#[test]
fn a_plain_exe_path_is_never_read_as_a_regex() {
    let mut w = rustdesk();
    w.exe_path = Some(r"C:\Program Files (x86)\Foo\foo.exe".into());
    let mut r = rule("literal");
    r.criteria.exe = w.exe_path.clone();
    assert!(matches(&r, &w));
}

#[test]
fn cmdline_matches_as_a_substring_by_default() {
    let mut r = rule("cmd");
    r.criteria.command_line = Some("--connect 123456789".into());
    assert!(matches(&r, &rustdesk()));
}

#[test]
fn cmdline_wrapped_in_slashes_is_a_regex() {
    let mut r = rule("cmd");
    r.criteria.command_line = Some(r"/--connect \d+/".into());
    assert!(matches(&r, &rustdesk()));
}

#[test]
fn a_criterion_on_a_missing_field_never_matches() {
    let mut r = rule("cmd");
    r.criteria.command_line = Some("--connect 123456789".into());
    let w = WindowInfo {
        command_line: None,
        ..rustdesk()
    };
    assert!(!matches(&r, &w));
}

#[test]
fn class_name_compares_exactly() {
    let mut r = rule("c");
    r.criteria.class_name = Some("RustdeskMultiWindow".into());
    assert!(matches(&r, &rustdesk()));
    r.criteria.class_name = Some("Rustdesk".into());
    assert!(!matches(&r, &rustdesk()));
}

#[test]
fn title_is_always_a_regex() {
    let mut r = rule("t");
    r.criteria.title = Some("^WK-EJEMPLO-01.*".into());
    assert!(matches(&r, &rustdesk()));
    r.criteria.title = Some("^OTRA-MAQUINA".into());
    assert!(!matches(&r, &rustdesk()));
}

#[test]
fn an_invalid_title_regex_never_matches_instead_of_throwing() {
    let mut r = rule("t");
    r.criteria.title = Some("[sin-cerrar".into());
    assert!(!matches(&r, &rustdesk()));
}

#[test]
fn all_present_criteria_must_hold() {
    let mut r = rule("and");
    r.criteria = MatchCriteria {
        exe: Some(r"C:\Program Files\RustDesk\rustdesk.exe".into()),
        class_name: Some("RustdeskMultiWindow".into()),
        title: Some("^NO-COINCIDE".into()),
        ..Default::default()
    };
    assert!(!matches(&r, &rustdesk()));
}

#[test]
fn the_first_matching_rule_wins_regardless_of_specificity() {
    let mut generic = rule("generica");
    generic.criteria.exe = rustdesk().exe_path;
    let mut specific = generic.clone();
    specific.name = "especifica".into();
    specific.criteria.command_line = Some("--connect 123456789".into());
    assert_eq!(
        "generica",
        first_match(&[generic, specific], &rustdesk()).unwrap().name
    );
}

#[test]
fn disabled_rules_are_skipped() {
    let mut off = rule("apagada");
    off.enabled = false;
    assert_eq!(
        "prendida",
        first_match(&[off, rule("prendida")], &rustdesk())
            .unwrap()
            .name
    );
}

#[test]
fn no_matching_rule_returns_null() {
    let mut r = rule("nada");
    r.criteria.exe = Some(r"C:\Windows\notepad.exe".into());
    assert!(first_match(&[r], &rustdesk()).is_none());
}

#[test]
fn aumid_compares_exactly_when_present() {
    let id = "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App";
    let mut r = rule("uwp");
    r.criteria.aumid = Some(id.into());
    let w = WindowInfo {
        aumid: Some(id.into()),
        ..rustdesk()
    };
    assert!(matches(&r, &w));
    assert!(!matches(&r, &rustdesk()));
}
