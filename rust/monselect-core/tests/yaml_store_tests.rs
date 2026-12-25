use crate::support::*;

#[test]
fn parses_monitor_aliases() {
    let s = parse(FULL).unwrap();
    assert_eq!(2, s.monitors.len());
    assert_eq!("BenQ (derecha)", s.monitor("benq").unwrap().label);
    assert!(s.monitor("benq").unwrap().path.contains("UID268"));
}

#[test]
fn parses_all_match_criteria() {
    let s = parse(FULL).unwrap();
    let r = &s.rules[0];
    assert_eq!(
        Some("C:/Program Files/RustDesk/rustdesk.exe"),
        r.criteria.exe.as_deref()
    );
    assert_eq!(
        Some("--connect 123456789"),
        r.criteria.command_line.as_deref()
    );
    assert_eq!(
        Some("RustdeskMultiWindow"),
        r.criteria.class_name.as_deref()
    );
    assert_eq!(Some("^WK-EJEMPLO-01.*"), r.criteria.title.as_deref());
    assert!(r.criteria.aumid.is_none());
}

#[test]
fn a_single_monitor_becomes_a_one_element_list() {
    let s = parse(FULL).unwrap();
    assert_eq!(["benq"], s.rules[0].place.monitor_aliases.as_slice());
    assert_eq!(WindowState::Borderless, s.rules[0].place.state);
}

#[test]
fn a_monitor_list_is_preserved_in_order() {
    let s = parse(FULL).unwrap();
    assert_eq!(
        ["benq", "vertical"],
        s.rules[1].place.monitor_aliases.as_slice()
    );
    assert_eq!(ApplyMode::Rotate, s.rules[1].apply);
}

#[test]
fn rules_default_to_enabled_all_and_the_global_defaults() {
    let s = parse(FULL).unwrap();
    let r = &s.rules[0];
    assert!(r.enabled);
    assert_eq!(ApplyMode::All, r.apply);
    assert_eq!(IfMissing::Skip, r.if_missing);
    assert_eq!(Some(DEFAULT_RETRY_MS.to_vec()), r.retry_ms);
}

#[test]
fn a_rule_overrides_the_global_defaults() {
    let s = parse(FULL).unwrap();
    let r = &s.rules[1];
    assert_eq!(IfMissing::Primary, r.if_missing);
    assert_eq!(Some(vec![0, 500]), r.retry_ms);
}

#[test]
fn round_trips_through_save_and_load() {
    let original = parse(FULL).unwrap();
    let f = file();
    save(&f.1, &original).unwrap();
    let reloaded = load(&f.1).unwrap();
    assert_eq!(original.monitors.len(), reloaded.monitors.len());
    assert_eq!(original.rules.len(), reloaded.rules.len());
    for (alias, m) in &original.monitors {
        assert_eq!(Some(m), reloaded.monitor(alias));
    }
    for (a, b) in original.rules.iter().zip(&reloaded.rules) {
        assert_eq!(a, b);
    }
}

#[test]
fn round_trips_values_that_need_yaml_escaping() {
    let s = parse(ESCAPING).unwrap();
    let f = file();
    save(&f.1, &s).unwrap();
    let r = load(&f.1).unwrap();
    assert_eq!(r"Monitor con \ backslash", r.monitor("benq").unwrap().label);
    assert_eq!("Regla con \"comillas\" adentro", r.rules[0].name);
    assert_eq!(Some(r"^WK-\d+\s*$"), r.rules[0].criteria.title.as_deref());
}

#[test]
fn round_trips_non_ascii_spanish_text_and_a_non_bmp_character() {
    let name = "JDownloader 2 🎉 (¡ó, café!)";
    let title = "JDownloader 2 - ¡Actualizaciones Disponibles! 🎉";
    let mut r = rule(name);
    r.criteria.title = Some(title.into());
    r.place = RulePlacement {
        monitor_aliases: vec!["display4".into()],
        state: WindowState::Maximized,
        rect: None,
    };
    let s = RuleSet {
        rules: vec![r],
        ..Default::default()
    };
    let f = file();
    save(&f.1, &s).unwrap();
    let raw = std::fs::read_to_string(&f.1).unwrap();
    assert!(!raw.contains("�"));
    assert!(raw.contains(name));
    assert!(raw.contains(title));
    let r = load(&f.1).unwrap();
    assert_eq!(name, r.rules[0].name);
    assert_eq!(Some(title), r.rules[0].criteria.title.as_deref());
}

#[test]
fn invalid_yaml_throws_a_readable_error() {
    let e = parse(
        "rules:
  - name: roto
   place: mal indentado
",
    )
    .unwrap_err();
    assert!(e.to_string().contains("rules.yaml"));
}

#[test]
fn an_unknown_state_names_the_offending_value() {
    let e = parse(
        "version: 1
rules:
  - name: estado invalido
    place:
      monitor: benq
      state: pantalla-completa
",
    )
    .unwrap_err();
    assert!(e.to_string().contains("pantalla-completa"));
}

#[test]
fn render_rule_produces_the_same_block_that_save_would_write_for_that_rule() {
    let mut s = parse(FULL).unwrap();
    s.rules.truncate(1);
    let rendered = render_rule(&s.rules[0]);
    let f = file();
    save(&f.1, &s).unwrap();
    assert!(
        std::fs::read_to_string(&f.1)
            .unwrap()
            .contains(rendered.trim_end())
    );
}

#[test]
fn a_rule_without_bleed_defaults_to_auto() {
    assert!(parse(FULL).unwrap().rules[0].bleed.is_none());
}

#[test]
fn bleed_auto_is_the_same_as_omitting_it() {
    assert!(bleed("auto").unwrap().rules[0].bleed.is_none());
}

#[test]
fn bleed_zero_is_an_explicit_override_not_auto() {
    assert_eq!(Some(0), bleed("0").unwrap().rules[0].bleed);
}

#[test]
fn an_explicit_bleed_value_is_parsed() {
    assert_eq!(Some(2), bleed("2").unwrap().rules[0].bleed);
}

#[test]
fn an_invalid_bleed_value_names_the_offending_rule_and_value() {
    let e = bleed("mucho").unwrap_err().to_string();
    assert!(e.contains("mal bleed"));
    assert!(e.contains("mucho"));
}

#[test]
fn bleed_round_trips_through_save_and_load() {
    let f = file();
    save(&f.1, &bleed("3").unwrap()).unwrap();
    assert_eq!(Some(3), load(&f.1).unwrap().rules[0].bleed);
}

#[test]
fn auto_bleed_is_not_written_to_the_file_at_all() {
    assert!(!render_rule(&parse(FULL).unwrap().rules[0]).contains("bleed"));
}

#[test]
fn a_rect_with_right_before_left_is_rejected() {
    let e = parse(
        "version: 1
rules:
  - name: rect invertido
    place:
      monitor: x
      state: normal
      rect: [100, 0, 50, 200]
",
    )
    .unwrap_err();
    assert!(e.to_string().contains("100"));
}

#[test]
fn a_rect_with_bottom_before_top_is_rejected() {
    assert!(
        parse(
            "version: 1
rules:
  - name: rect invertido
    place:
      monitor: x
      state: normal
      rect: [0, 200, 100, 50]
"
        )
        .is_err()
    );
}

#[test]
fn an_empty_document_yields_an_empty_rule_set() {
    let s = parse(
        "version: 1
",
    )
    .unwrap();
    assert!(s.rules.is_empty());
    assert!(s.monitors.is_empty());
}

#[test]
fn update_does_not_discard_a_rule_appended_by_another_writer_in_between() {
    let f = file();
    save(&f.1, &set_with(rule("Google Chat"))).unwrap();
    let early = load(&f.1).unwrap();
    assert_eq!(1, early.rules.len());
    update(&f.1, |current| {
        let mut s = current.clone();
        s.rules.push(rule("JDownloader2"));
        Ok(Some(s))
    })
    .unwrap();
    update(&f.1, |current| {
        let mut s = current.clone();
        for r in &mut s.rules {
            if r.name == "Google Chat" {
                r.enabled = false;
            }
        }
        Ok(Some(s))
    })
    .unwrap();
    let final_set = load(&f.1).unwrap();
    assert_eq!(2, final_set.rules.len());
    assert!(final_set.rules.iter().any(|r| r.name == "JDownloader2"));
    assert!(
        final_set
            .rules
            .iter()
            .any(|r| r.name == "Google Chat" && !r.enabled)
    );
}

#[test]
fn save_with_a_stale_in_memory_snapshot_does_lose_a_concurrently_appended_rule() {
    let f = file();
    save(&f.1, &set_with(rule("Google Chat"))).unwrap();
    let mut stale = load(&f.1).unwrap();
    update(&f.1, |current| {
        let mut s = current.clone();
        s.rules.push(rule("JDownloader2"));
        Ok(Some(s))
    })
    .unwrap();
    for r in &mut stale.rules {
        r.enabled = false;
    }
    save(&f.1, &stale).unwrap();
    let final_set = load(&f.1).unwrap();
    assert!(!final_set.rules.iter().any(|r| r.name == "JDownloader2"));
    assert_eq!(1, final_set.rules.len());
}

#[test]
fn a_failed_write_leaves_the_original_file_untouched() {
    let f = file();
    let mut s = parse(FULL).unwrap();
    save(&f.1, &s).unwrap();
    let before = std::fs::read_to_string(&f.1).unwrap();
    std::fs::create_dir(f.0.path().join("rules.yaml.bak")).unwrap();
    s.rules.truncate(1);
    assert!(save(&f.1, &s).is_err());
    assert_eq!(before, std::fs::read_to_string(&f.1).unwrap());
}

#[test]
fn save_keeps_a_rolling_backup_of_the_previous_contents() {
    let f = file();
    let mut s = set_with(rule("A"));
    save(&f.1, &s).unwrap();
    let backup = f.0.path().join("rules.yaml.bak");
    assert!(!backup.exists());
    s.rules.push(rule("B"));
    save(&f.1, &s).unwrap();
    assert_eq!(1, load(&backup).unwrap().rules.len());
    s.rules.remove(0);
    save(&f.1, &s).unwrap();
    assert_eq!(2, load(&backup).unwrap().rules.len());
}

const FULL: &str = r###"version: 1
monitors:
  benq:
    path: '\\?\DISPLAY#BNQ7820#1&aaaa&0&UID268#{guid}'
    label: "BenQ (derecha)"
  vertical:
    path: '\\?\DISPLAY#GSM57EE#1&aaaa&0&UID264#{guid}'
    label: "LG (vertical)"
defaults:
  if_missing: skip
  retry_ms: [0, 150, 400, 800]
rules:
  - name: RustDesk
    enabled: true
    match:
      exe: "C:/Program Files/RustDesk/rustdesk.exe"
      cmdline: "--connect 123456789"
      class: RustdeskMultiWindow
      title: "^WK-EJEMPLO-01.*"
    place:
      monitor: benq
      state: borderless
    apply: all
  - name: Chrome rotando
    match:
      exe: "C:/Program Files/Google/Chrome/Application/chrome.exe"
    place:
      monitor: [benq, vertical]
      state: maximized
    apply: rotate
    if_missing: primary
    retry_ms: [0, 500]"###;
const ESCAPING: &str = r###"version: 1
monitors:
  benq:
    path: '\\?\DISPLAY#BNQ7820#1&aaaa&0&UID268#{guid}'
    label: "Monitor con \\ backslash"
rules:
  - name: "Regla con \"comillas\" adentro"
    match:
      title: "^WK-\\d+\\s*$"
    place:
      monitor: benq
      state: normal"###;

fn file() -> (tempfile::TempDir, std::path::PathBuf) {
    let d = tempdir().unwrap();
    let p = d.path().join("rules.yaml");
    (d, p)
}
fn bleed(value: &str) -> std::result::Result<RuleSet, FormatError> {
    parse(&format!(
        "version: 1\nrules:\n  - name: mal bleed\n    place:\n      monitor: x\n      state: maximized\n    bleed: {value}\n"
    ))
}
