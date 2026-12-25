use crate::support::*;

#[test]
fn converts_a_desktop_rect_into_monitor_coordinates() {
    let f = migration_file(1, "vertical", Some(Rect::new(1920, -842, 3000, 102)));
    migrate(&f.1, monitors()).unwrap();
    assert_eq!(
        Some(Rect::new(0, 0, 1080, 944)),
        load(&f.1).unwrap().rules[0].place.rect
    );
}

#[test]
fn raises_the_file_version_so_the_engine_reads_the_new_space() {
    let f = migration_file(1, "vertical", Some(Rect::new(1920, -842, 3000, 102)));
    migrate(&f.1, monitors()).unwrap();
    assert_eq!(2, load(&f.1).unwrap().version);
}

#[test]
fn the_window_lands_where_it_landed_before_the_migration() {
    let f = migration_file(1, "vertical", Some(Rect::new(1920, -842, 3000, 102)));
    let before = load(&f.1).unwrap();
    migrate(&f.1, monitors()).unwrap();
    let after = load(&f.1).unwrap();
    let a = compute(
        &vertical(),
        WindowState::Normal,
        before.rules[0].place.rect,
        Rect::default(),
        before.rect_space(),
    );
    let b = compute(
        &vertical(),
        WindowState::Normal,
        after.rules[0].place.rect,
        Rect::default(),
        after.rect_space(),
    );
    assert_eq!(a.expected_bounds, b.expected_bounds);
}

#[test]
fn reports_what_it_converted() {
    let f = migration_file(1, "vertical", Some(Rect::new(1920, -842, 3000, 102)));
    let r = migrate(&f.1, monitors()).unwrap();
    assert!(r.applied);
    assert_eq!(1, r.rects.len());
    assert_eq!("WhatsApp", r.rects[0].rule_name);
    assert_eq!(Rect::new(1920, -842, 3000, 102), r.rects[0].old_rect);
    assert_eq!(Rect::new(0, 0, 1080, 944), r.rects[0].new_rect);
}

#[test]
fn refuses_to_migrate_when_a_rule_points_at_a_monitor_that_is_not_connected() {
    let f = migration_file(1, "fantasma", Some(Rect::new(1920, -842, 3000, 102)));
    let before = std::fs::read(&f.1).unwrap();
    let r = migrate(&f.1, monitors()).unwrap();
    assert!(!r.applied);
    assert_eq!(before, std::fs::read(&f.1).unwrap());
    assert_eq!(1, load(&f.1).unwrap().version);
}

#[test]
fn leaves_an_already_migrated_file_untouched() {
    let f = migration_file(2, "vertical", Some(Rect::new(0, 0, 1080, 944)));
    let before = std::fs::read(&f.1).unwrap();
    let r = migrate(&f.1, monitors()).unwrap();
    assert!(!r.applied);
    assert_eq!(before, std::fs::read(&f.1).unwrap());
}

#[test]
fn migrates_a_file_whose_rules_have_no_rect_at_all() {
    let f = migration_file(1, "vertical", None);
    let r = migrate(&f.1, monitors()).unwrap();
    assert!(r.applied);
    assert!(r.rects.is_empty());
    assert_eq!(2, load(&f.1).unwrap().version);
}

#[test]
fn does_nothing_when_there_is_no_config_file_yet() {
    let d = tempdir().unwrap();
    let path = d.path().join("rules.yaml");
    assert!(!migrate(&path, monitors()).unwrap().applied);
    assert!(!path.exists());
}

fn monitors() -> Arc<dyn MonitorSystem> {
    Arc::new(FakeMonitorSystem::default())
}
fn migration_file(
    version: i32,
    alias: &str,
    rect: Option<Rect>,
) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempdir().unwrap();
    let path = dir.path().join("rules.yaml");
    let mut r = rule(if rect.is_some() {
        "WhatsApp"
    } else {
        "JDownloader2"
    });
    r.place = RulePlacement {
        monitor_aliases: vec![alias.into()],
        state: if rect.is_some() {
            WindowState::Normal
        } else {
            WindowState::Maximized
        },
        rect,
    };
    r.bleed = Some(1);
    let mut s = set_with(r);
    s.version = version;
    s.monitors.push((
        "fantasma".into(),
        MonitorAlias {
            path: disconnected().id.0,
            label: "El que se llevaron".into(),
        },
    ));
    std::fs::write(&path, render(&s)).unwrap();
    (dir, path)
}
