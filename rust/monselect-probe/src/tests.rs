#[path = "../../monselect-core/tests/support/mod.rs"]
mod support;
use super::*;
use monselect_core::{
    win32::{Rect, ShowCommand},
    windows::{BorderlessRecord, WindowSystem},
};

struct StubProbe(monselect_core::windows::WindowInfo);
impl WindowDescriber for StubProbe {
    fn describe(
        &self,
        _: isize,
    ) -> monselect_core::windows::Result<Option<monselect_core::windows::WindowInfo>> {
        Ok(Some(self.0.clone()))
    }
    fn start_ticks_of(&self, _: u32) -> i64 {
        1
    }
    fn measure_content_inset(&self, _: isize) -> i32 {
        0
    }
}

#[test]
fn real_engine_and_borderless_placer_cannot_write_windows_or_files() {
    use monselect_core::{
        rules::{MatchCriteria, MonitorAlias, Rule, RulePlacement, RuleSet},
        win32::style,
        windows::{WindowInfo, WindowState},
    };
    let inner = Arc::new(support::FakeWindowSystem::default());
    let bounds = Rect::new(100, 100, 900, 700);
    inner.add(7, bounds, style::CAPTION);
    let system = Arc::new(recording::RecordingWindowSystem::new(inner.clone()));
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../target/test-data/parity-must-not-exist/borderless.json");
    assert!(!path.parent().unwrap().exists());
    let store = Arc::new(Mutex::new(StyleStore::read_only(&path)));
    let probe = Arc::new(StubProbe(WindowInfo {
        handle: 7,
        process_id: 8,
        exe_path: Some("app.exe".into()),
        bounds,
        ..Default::default()
    }));
    let log = Arc::new(ApplyLog::default());
    let engine = RuleEngine::new(
        probe,
        support::registry(),
        WindowPlacer {
            system: system.clone(),
            styles: store.clone(),
        },
        RetryScheduler {
            system: system.clone(),
            delay: Arc::new(NoDelay),
        },
        log.clone(),
    );
    engine.update_rules(RuleSet {
        version: 2,
        monitors: vec![(
            "above".into(),
            MonitorAlias {
                path: support::above().id.0,
                label: "arriba".into(),
            },
        )],
        rules: vec![Rule::new(
            "sin marco",
            MatchCriteria {
                exe: Some("app.exe".into()),
                ..Default::default()
            },
            RulePlacement {
                monitor_aliases: vec!["above".into()],
                state: WindowState::Borderless,
                rect: None,
            },
        )],
    });
    assert_eq!(
        engine.handle(7, &Cancellation::default(), true),
        ApplyResult::Resisted
    );
    assert_eq!(log.recent()[0].attempts, 4);
    assert_eq!(system.calls().len(), 12);
    assert!(inner.calls().is_empty());
    assert_eq!(inner.window(7).style, style::CAPTION);
    assert!(store.lock().unwrap().get(7).is_some());
    assert!(!path.parent().unwrap().exists());
}

#[test]
fn startup_heals_and_migrates_in_memory_and_defers_when_monitor_is_missing() {
    use monselect_core::rules::{
        ApplyMode, MatchCriteria, MonitorAlias, Rule, RulePlacement, RuleSet,
    };
    let above = support::above();
    let old_path = above.id.0.replace("aaaa", "bbbb");
    let mut rule = Rule::new(
        "rotar",
        MatchCriteria {
            exe: Some("app.exe".into()),
            ..Default::default()
        },
        RulePlacement {
            monitor_aliases: vec!["ABOVE".into(), "primary".into()],
            state: monselect_core::windows::WindowState::Normal,
            rect: Some(Rect::new(10, -1000, 100, -900)),
        },
    );
    rule.apply = ApplyMode::Rotate;
    let set = RuleSet {
        version: 1,
        monitors: vec![(
            "above".into(),
            MonitorAlias {
                path: old_path.clone(),
                label: "arriba".into(),
            },
        )],
        rules: vec![rule],
    };
    let prepared = configuration::prepare(set.clone(), &support::registry()).unwrap();
    assert_eq!(prepared.monitor("above").unwrap().path, above.id.0);
    assert_eq!(prepared.version, 2);
    assert_eq!(
        prepared.rules[0].place.rect,
        Some(Rect::new(10, 80, 100, 180))
    );
    assert_eq!(set.version, 1);
    assert_eq!(set.monitor("above").unwrap().path, old_path);
    let mut duplicated = set.clone();
    duplicated.rules.push(duplicated.rules[0].clone());
    assert!(configuration::prepare(duplicated, &support::registry()).is_err());
    let deferred = configuration::prepare(
        set.clone(),
        &MonitorRegistry::new(Arc::new(support::FakeMonitorSystem(vec![]))),
    )
    .unwrap();
    assert_eq!(deferred, set);
}

#[test]
fn writes_are_recorded_and_never_forwarded() {
    let inner = Arc::new(support::FakeWindowSystem::default());
    let r = Rect::new(-1920, -1080, 0, 0);
    inner.add(0xabc, r, 123);
    let system = recording::RecordingWindowSystem::new(inner.clone());
    system.set_square_corners(0xabc);
    system.set_style(0xabc, u32::MAX).unwrap();
    system.apply_frame_change(0xabc).unwrap();
    system.set_placement(0xabc, ShowCommand::Normal, r).unwrap();
    system.show(0xabc, ShowCommand::Maximized).unwrap();
    assert!(inner.calls().is_empty());
    assert_eq!(inner.window(0xabc).style, 123);
    let calls = system.calls();
    assert!(calls.iter().all(|c| c.handle == 0xabc));
    let line = json::render(
        0xabc,
        Some("C:\\á\\app.exe"),
        "Clase\n\"\\😀",
        None,
        &calls,
        "",
    );
    assert_eq!(line, include_str!("../../parity-fixture.jsonl").trim_end());
}

#[test]
fn reads_reach_inner_and_retries_keep_all_attempts() {
    let inner = Arc::new(support::FakeWindowSystem::default());
    let r = Rect::new(1, 2, 31, 42);
    inner.add(7, r, 123);
    inner.edit(7, |w| {
        w.ex_style = 22;
        w.owned = true;
        w.content_inset = 2;
    });
    let system = Arc::new(recording::RecordingWindowSystem::new(inner.clone()));
    assert!(system.is_window(7));
    assert!(system.is_visible(7));
    assert_eq!(system.get_bounds(7), r);
    assert_eq!(system.get_visible_bounds(7), r);
    assert_eq!(system.get_style(7), 123);
    assert_eq!(system.get_ex_style(7), 22);
    assert!(system.has_owner(7));
    assert_eq!(system.measure_content_inset(7), 2);
    let retry = RetryScheduler {
        system: system.clone(),
        delay: Arc::new(NoDelay),
    };
    let outcome = retry
        .run(
            7,
            &[99999, 99999, 99999],
            Rect::new(10, 20, 50, 60),
            || system.show(7, ShowCommand::Normal),
            &Cancellation::default(),
            monselect_core::windows::WindowState::Normal,
            Rect::default(),
        )
        .unwrap();
    assert_eq!(outcome.attempts, 3);
    assert!(!outcome.settled);
    assert_eq!(system.calls().len(), 3);
    assert!(inner.calls().is_empty());
}

#[test]
fn read_only_styles_load_and_remember_without_disk_changes() {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/test-data/parity-readonly.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let original = r#"[{"Handle":7,"ProcessId":8,"ProcessStartTicks":9,"OriginalStyle":10}]"#;
    std::fs::write(&path, original).unwrap();
    let mut store = StyleStore::read_only(&path);
    store.load().unwrap();
    assert_eq!(store.get(7).unwrap().original_style, 10);
    store.remember(BorderlessRecord {
        handle: 8,
        process_id: 1,
        process_start_ticks: 2,
        original_style: 3,
    });
    store.save();
    assert!(store.get(8).is_some());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
    std::fs::remove_file(&path).unwrap();
    store.save();
    assert!(!path.exists());
    assert!(!path.with_extension("json.tmp").exists());
}
