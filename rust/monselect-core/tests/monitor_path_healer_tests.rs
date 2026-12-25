use crate::support::*;

#[test]
fn rewrites_a_stale_path_onto_the_live_one() {
    let f = file(vec![("benq", stale(&right()), "BenQ (derecha)")]);
    heal(&f.1, monitors()).unwrap();
    assert_eq!(
        right().id.0,
        load(&f.1).unwrap().monitor("benq").unwrap().path
    );
}

#[test]
fn keeps_the_alias_its_handwritten_label_and_the_rules_that_point_at_it() {
    let f = file(vec![("benq", stale(&right()), "BenQ (derecha)")]);
    heal(&f.1, monitors()).unwrap();
    let s = load(&f.1).unwrap();
    assert_eq!("BenQ (derecha)", s.monitor("benq").unwrap().label);
    assert_eq!(1, s.rules.len());
    assert_eq!("JDownloader2", s.rules[0].name);
    assert_eq!("benq", s.rules[0].place.monitor_aliases[0]);
}

#[test]
fn reports_every_path_it_healed() {
    let f = file(vec![("benq", stale(&right()), "BenQ (derecha)")]);
    let paths = fields(heal(&f.1, monitors()).unwrap(), MonitorHealField::Path);
    assert_eq!(1, paths.len());
    assert_eq!("benq", paths[0].alias);
    assert_eq!(stale(&right()), paths[0].old_value);
    assert_eq!(right().id.0, paths[0].new_value);
}

#[test]
fn leaves_the_file_untouched_when_every_path_already_matches() {
    let f = file(vec![("benq", right().id.0, "BenQ (derecha)")]);
    let before = std::fs::read(&f.1).unwrap();
    assert!(heal(&f.1, monitors()).unwrap().is_empty());
    assert_eq!(before, std::fs::read(&f.1).unwrap());
    assert!(!f.0.path().join("rules.yaml.bak").exists());
}

#[test]
fn leaves_alone_an_alias_whose_panel_is_not_connected() {
    let f = file(vec![("benq", disconnected().id.0, "El que se llevaron")]);
    let before = std::fs::read(&f.1).unwrap();
    assert!(heal(&f.1, monitors()).unwrap().is_empty());
    assert_eq!(before, std::fs::read(&f.1).unwrap());
    assert!(!f.0.path().join("rules.yaml.bak").exists());
}

#[test]
fn leaves_alone_an_alias_whose_stable_key_is_ambiguous() {
    let f = file(vec![("benq", stale(&right()), "BenQ (derecha)")]);
    let before = std::fs::read(&f.1).unwrap();
    let twins = Arc::new(FakeMonitorSystem(vec![
        right(),
        MonitorInfo {
            id: MonitorId(r"\\?\DISPLAY#BNQ7820#9&bbbb&0&UID268#{guid}".into()),
            gdi_name: r"\\.\DISPLAY8".into(),
            ..right()
        },
    ]));
    assert!(heal(&f.1, twins).unwrap().is_empty());
    assert_eq!(before, std::fs::read(&f.1).unwrap());
    assert!(!f.0.path().join("rules.yaml.bak").exists());
}

#[test]
fn heals_every_stale_alias_in_one_pass() {
    let f = file(vec![
        ("benq", stale(&right()), "BenQ (derecha)"),
        ("vertical", stale(&vertical()), "LG (vertical)"),
    ]);
    let h = heal(&f.1, monitors()).unwrap();
    assert_eq!(2, fields(h, MonitorHealField::Path).len());
    let s = load(&f.1).unwrap();
    assert_eq!(right().id.0, s.monitor("benq").unwrap().path);
    assert_eq!(vertical().id.0, s.monitor("vertical").unwrap().path);
}

#[test]
fn does_nothing_when_there_is_no_config_file_yet() {
    let d = tempdir().unwrap();
    let path = d.path().join("rules.yaml");
    assert!(heal(&path, monitors()).unwrap().is_empty());
    assert!(!path.exists());
}

#[test]
fn refreshes_a_generated_label_that_went_stale() {
    let f = file(vec![("benq", right().id.0, "DISPLAY9 1920x1080")]);
    let h = heal(&f.1, monitors()).unwrap();
    assert_eq!(
        "DISPLAY4 1920x1080",
        load(&f.1).unwrap().monitor("benq").unwrap().label
    );
    let labels = fields(h, MonitorHealField::Label);
    assert_eq!(1, labels.len());
    assert_eq!("DISPLAY9 1920x1080", labels[0].old_value);
    assert_eq!("DISPLAY4 1920x1080", labels[0].new_value);
}

#[test]
fn never_overwrites_a_label_that_a_person_wrote() {
    let f = file(vec![("benq", stale(&right()), "BenQ (derecha)")]);
    assert!(fields(heal(&f.1, monitors()).unwrap(), MonitorHealField::Label).is_empty());
    assert_eq!(
        "BenQ (derecha)",
        load(&f.1).unwrap().monitor("benq").unwrap().label
    );
}

#[test]
fn refreshes_a_stale_label_even_when_the_path_is_already_exact() {
    let f = file(vec![("benq", right().id.0, "DISPLAY4 1024x768")]);
    let h = heal(&f.1, monitors()).unwrap();
    assert!(fields(h.clone(), MonitorHealField::Path).is_empty());
    assert_eq!(1, fields(h, MonitorHealField::Label).len());
    assert_eq!(
        "DISPLAY4 1920x1080",
        load(&f.1).unwrap().monitor("benq").unwrap().label
    );
}

#[test]
fn marks_the_primary_monitor_in_a_refreshed_label() {
    let f = file(vec![("principal", primary().id.0, "DISPLAY7 800x600")]);
    heal(&f.1, monitors()).unwrap();
    assert_eq!(
        "DISPLAY1 1920x1080 (principal)",
        load(&f.1).unwrap().monitor("principal").unwrap().label
    );
}

fn monitors() -> Arc<dyn MonitorSystem> {
    Arc::new(FakeMonitorSystem::default())
}
fn stale(m: &MonitorInfo) -> String {
    m.id.0.replace("1&aaaa&0", "7&25cebdba&0")
}
fn fields(heals: Vec<MonitorHeal>, field: MonitorHealField) -> Vec<MonitorHeal> {
    heals.into_iter().filter(|h| h.field == field).collect()
}
fn file(monitors: Vec<(&str, String, &str)>) -> (tempfile::TempDir, std::path::PathBuf) {
    let d = tempdir().unwrap();
    let p = d.path().join("rules.yaml");
    let monitors_block = monitors
        .into_iter()
        .map(|(alias, path, label)| {
            format!("  {alias}:\n    path: '{path}'\n    label: \"{label}\"\n")
        })
        .collect::<String>();
    let yaml = format!(
        r#"version: 1

monitors:
{monitors_block}defaults:
  if_missing: skip
  retry_ms: [0, 150, 400, 800]

rules:
  - name: JDownloader2
    match:
      exe: "C:/Program Files/JDownloader/JDownloader2.exe"
      class: SunAwtFrame
    place:
      monitor: benq
      state: maximized"#
    );
    std::fs::write(&p, yaml).unwrap();
    (d, p)
}

#[test]
fn handwritten_fixture_differs_from_rendered_yaml() {
    let f = file(vec![("benq", right().id.0, "BenQ (derecha)")]);
    assert_ne!(
        std::fs::read(&f.1).unwrap(),
        render(&load(&f.1).unwrap()).into_bytes()
    );
    assert!(
        std::fs::read_to_string(&f.1)
            .unwrap()
            .contains("name: JDownloader2")
    );
}
