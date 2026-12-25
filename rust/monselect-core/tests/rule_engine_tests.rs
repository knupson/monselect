use crate::support::*;

#[test]
fn a_window_with_no_matching_rule_is_left_alone() {
    let f = fixture();
    let mut w = describe(1);
    w.exe_path = Some(r"C:\Windows\notepad.exe".into());
    f.probe.windows.lock().unwrap().insert(1, w);
    let e = f.build(engine_set(vec![make_rule("rustdesk")]));
    assert_eq!(ApplyResult::NoMatch, handle(&e, 1));
    assert!(f.s.calls().is_empty());
}

#[test]
fn a_matching_rule_places_the_window_and_logs_it() {
    let f = fixture();
    f.s.set_observed_bounds(1, right().work_area);
    let e = f.build(engine_set(vec![make_rule("rustdesk")]));
    assert_eq!(ApplyResult::Applied, handle(&e, 1));
    assert!(e.log.recent().iter().any(|e|e.rule_name.as_deref()==Some("rustdesk")&&e.result==ApplyResult::Applied));
}

#[test]
fn a_maximized_window_is_applied_despite_the_dwm_invisible_resize_border() {
    let f = fixture();
    f.s.set_observed_bounds(1, right().work_area.expand(8));
    let e = f.build(engine_set(vec![make_rule("rustdesk")]));
    assert_eq!(ApplyResult::Applied, handle(&e, 1));
    assert!(
        e.log
            .recent()
            .iter()
            .any(|e| e.result == ApplyResult::Applied && e.attempts == 1)
    );
}

#[test]
fn a_missing_monitor_with_skip_does_not_place_the_window() {
    let f = fixture();
    let mut r = make_rule("fantasma");
    r.place.monitor_aliases = vec!["fantasma".into()];
    let e = f.build(engine_set(vec![r]));
    assert_eq!(ApplyResult::Skipped, handle(&e, 1));
    assert!(f.s.calls().is_empty());
    assert!(
        e.log
            .recent()
            .iter()
            .any(|e| e.result == ApplyResult::Skipped)
    );
}

#[test]
fn a_missing_monitor_with_primary_falls_back() {
    let f = fixture();
    f.s.set_observed_bounds(1, primary().work_area);
    let mut r = make_rule("fantasma");
    r.if_missing = IfMissing::Primary;
    r.place.monitor_aliases = vec!["fantasma".into()];
    let e = f.build(engine_set(vec![r]));
    assert_eq!(ApplyResult::Applied, handle(&e, 1));
}

#[test]
fn an_alias_that_is_not_declared_is_skipped_and_logged() {
    let f = fixture();
    let mut r = make_rule("typo");
    r.place.monitor_aliases = vec!["beqn".into()];
    let e = f.build(engine_set(vec![r]));
    assert_eq!(ApplyResult::Skipped, handle(&e, 1));
    assert!(
        e.log
            .recent()
            .iter()
            .any(|e| e.detail.as_ref().is_some_and(|d| d.contains("beqn")))
    );
}

#[test]
fn a_stale_monitor_path_still_places_the_window_and_says_so_in_the_log() {
    let f = fixture();
    f.s.set_observed_bounds(1, right().work_area);
    let mut set = engine_set(vec![make_rule("rustdesk")]);
    set.monitors[0].1.path = right().id.0.replace("1&aaaa&0", "7&14843091&0");
    let e = f.build(set);
    assert_eq!(ApplyResult::Applied, handle(&e, 1));
    assert!(
        e.log
            .recent()
            .iter()
            .any(|e| e.detail.as_ref().is_some_and(|d| d.contains("panel+UID")))
    );
}

#[test]
fn apply_all_places_every_matching_window() {
    let f = fixture();
    for h in [1, 2, 3] {
        f.add(h, right().work_area);
    }
    let e = f.build(engine_set(vec![make_rule("todas")]));
    for h in [1, 2, 3] {
        assert_eq!(ApplyResult::Applied, handle(&e, h));
    }
}

#[test]
fn apply_first_only_places_the_first_window_of_a_process() {
    let f = fixture();
    for h in [1, 2] {
        f.add(h, right().work_area);
    }
    let mut r = make_rule("primera");
    r.apply = ApplyMode::First;
    let e = f.build(engine_set(vec![r]));
    assert_eq!(ApplyResult::Applied, handle(&e, 1));
    assert_eq!(ApplyResult::Ignored, handle(&e, 2));
}

#[test]
fn apply_rotate_cycles_through_the_monitor_list() {
    let f = fixture();
    for h in [1, 2, 3] {
        f.add(h, CURRENT);
    }
    let mut r = make_rule("rotando");
    r.apply = ApplyMode::Rotate;
    r.place.monitor_aliases = vec!["benq".into(), "vertical".into()];
    let e = f.build(engine_set(vec![r]));
    for h in [1, 2, 3] {
        handle(&e, h);
    }
    let details = e
        .log
        .recent()
        .into_iter()
        .map(|e| e.detail.unwrap_or_default())
        .collect::<Vec<_>>();
    assert!(details.iter().any(|d| d.contains("DISPLAY4")));
    assert!(details.iter().any(|d| d.contains("DISPLAY3")));
    assert_eq!(2, details.iter().filter(|d| d.contains("DISPLAY4")).count());
}

#[test]
fn a_window_that_never_settles_is_logged_as_resisted() {
    let f = fixture();
    f.s.edit(1, |w| {
        w.fights_back_to = Some(CURRENT);
        w.fights_for_attempts = 99;
    });
    let mut r = make_rule("rebelde");
    r.retry_ms = Some(vec![0, 0]);
    let e = f.build(engine_set(vec![r]));
    assert_eq!(ApplyResult::Resisted, handle(&e, 1));
    assert!(
        e.log
            .recent()
            .iter()
            .any(|e| e.result == ApplyResult::Resisted && e.attempts == 2)
    );
}

#[test]
fn an_exception_in_the_pipeline_is_logged_instead_of_escaping() {
    let f = fixture();
    f.probe
        .fail
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let e = f.build(engine_set(vec![make_rule("rustdesk")]));
    assert_eq!(ApplyResult::Resisted, handle(&e, 1));
    assert!(
        e.log
            .recent()
            .iter()
            .any(|e| e.detail.as_ref().is_some_and(|d| d.contains("boom")))
    );
}

#[test]
fn update_rules_lets_a_first_mode_rule_place_again_for_a_process_it_already_saw() {
    let f = fixture();
    f.s.set_observed_bounds(1, right().work_area);
    let mut r = make_rule("primera");
    r.apply = ApplyMode::First;
    let set = engine_set(vec![r]);
    let e = f.build(set.clone());
    assert_eq!(ApplyResult::Applied, handle(&e, 1));
    e.update_rules(set);
    assert_eq!(ApplyResult::Applied, handle(&e, 1));
}

#[test]
fn apply_rule_async_places_only_windows_matching_that_specific_rule() {
    let f = fixture();
    f.add(2, CURRENT);
    f.s.set_observed_bounds(1, right().work_area);
    f.probe
        .windows
        .lock()
        .unwrap()
        .get_mut(&2)
        .unwrap()
        .exe_path = Some(r"C:\Windows\notepad.exe".into());
    let r = make_rule("rustdesk");
    let e = f.build(engine_set(vec![r.clone()]));
    assert_eq!(1, e.apply_rule(&r, [1, 2], &Cancellation::default()));
    assert!(
        e.log
            .recent()
            .iter()
            .any(|e| e.handle == 1 && e.result == ApplyResult::Applied)
    );
    assert!(!e.log.recent().iter().any(|e| e.handle == 2));
}

#[test]
fn apply_rule_async_ignores_the_rules_priority_and_the_already_placed_gate() {
    let f = fixture();
    let earlier = make_rule("primero-en-el-archivo");
    let mut target = make_rule("la-que-quiero-probar");
    target.place.monitor_aliases = vec!["vertical".into()];
    let e = f.build(engine_set(vec![earlier, target.clone()]));
    f.s.set_observed_bounds(1, right().work_area);
    handle(&e, 1);
    f.s.set_observed_bounds(1, vertical().work_area);
    assert_eq!(1, e.apply_rule(&target, [1], &Cancellation::default()));
    assert!(
        e.log
            .recent()
            .iter()
            .any(|e| e.rule_name.as_deref() == Some("la-que-quiero-probar")
                && e.result == ApplyResult::Applied)
    );
}

#[test]
fn a_rule_with_bleed_settles_on_the_first_attempt() {
    let f = fixture();
    let mut r = normal_rule(Rect::new(1920, -842, 3000, 102), Some(1));
    r.retry_ms = Some(DEFAULT_RETRY_MS.to_vec());
    let e = f.build(engine_set(vec![r]));
    assert_eq!(ApplyResult::Applied, handle(&e, 1));
    let log = e.log.recent();
    assert_eq!(1, log.len());
    assert_eq!(1, log[0].attempts);
}

#[test]
fn a_version_2_ruleset_reads_the_rect_as_an_offset_inside_its_monitor() {
    let f = fixture();
    let mut set = engine_set(vec![normal_rule(Rect::new(0, 0, 100, 50), Some(0))]);
    set.version = 2;
    let e = f.build(set);
    handle(&e, 1);
    assert_eq!(Rect::new(3000, 0, 3100, 50), f.s.window(1).normal_position);
}

#[test]
fn a_version_1_ruleset_keeps_reading_the_rect_as_desktop_coordinates() {
    let f = fixture();
    let rect = Rect::new(3100, 50, 3200, 100);
    let e = f.build(engine_set(vec![normal_rule(rect, Some(0))]));
    handle(&e, 1);
    assert_eq!(rect, f.s.window(1).normal_position);
}

#[test]
fn a_minimized_rule_with_bleed_still_takes_a_single_attempt() {
    let f = fixture();
    let mut r = make_rule("minimizada");
    r.place.state = WindowState::Minimized;
    r.retry_ms = Some(vec![0, 150, 400]);
    r.bleed = Some(1);
    let e = f.build(engine_set(vec![r]));
    assert_eq!(ApplyResult::Applied, handle(&e, 1));
    let log = e.log.recent();
    assert_eq!(1, log.len());
    assert_eq!(1, log[0].attempts);
}

#[test]
fn auto_bleed_asks_the_probe_and_expands_the_placed_rect() {
    let f = fixture();
    f.probe.inset.store(1, std::sync::atomic::Ordering::SeqCst);
    let e = f.build(engine_set(vec![normal_rule(
        Rect::new(1920, -842, 3000, 102),
        None,
    )]));
    handle(&e, 1);
    assert_eq!(
        Rect::new(1919, -843, 3001, 103),
        f.s.window(1).normal_position
    );
}

#[test]
fn an_explicit_bleed_of_zero_never_expands_even_if_the_probe_would_measure_more() {
    let f = fixture();
    f.probe.inset.store(5, std::sync::atomic::Ordering::SeqCst);
    let rect = Rect::new(1920, -842, 3000, 102);
    let e = f.build(engine_set(vec![normal_rule(rect, Some(0))]));
    handle(&e, 1);
    assert_eq!(rect, f.s.window(1).normal_position);
}

#[test]
fn an_explicit_bleed_overrides_the_probes_measurement() {
    let f = fixture();
    f.probe.inset.store(1, std::sync::atomic::Ordering::SeqCst);
    let e = f.build(engine_set(vec![normal_rule(
        Rect::new(1920, -842, 3000, 102),
        Some(3),
    )]));
    handle(&e, 1);
    assert_eq!(
        Rect::new(1917, -845, 3003, 105),
        f.s.window(1).normal_position
    );
}

#[test]
fn the_log_keeps_only_the_most_recent_entries() {
    let log = ApplyLog::new(3);
    for i in 0..10 {
        log.add(ApplyEntry {
            at: std::time::SystemTime::now(),
            handle: i,
            title: format!("w{i}"),
            rule_name: None,
            result: ApplyResult::NoMatch,
            attempts: 0,
            detail: None,
        });
    }
    assert_eq!(3, log.recent().len());
    assert_eq!("w9", log.recent().last().unwrap().title);
}

#[test]
fn an_invisible_window_is_ignored_before_any_rule_is_even_considered() {
    let f = fixture();
    invisible(&f);
    let e = f.build(engine_set(vec![make_rule("rustdesk")]));
    assert_eq!(ApplyResult::Ignored, handle(&e, 1));
    assert!(f.s.calls().is_empty());
    assert!(e.log.recent().is_empty());
}

#[test]
fn forcing_a_reapply_does_not_reach_an_invisible_window_either() {
    let f = fixture();
    invisible(&f);
    let e = f.build(engine_set(vec![make_rule("rustdesk")]));
    assert_eq!(
        ApplyResult::Ignored,
        e.handle(1, &Cancellation::default(), true)
    );
    assert!(f.s.calls().is_empty());
}

#[test]
fn testing_one_rule_from_the_gui_skips_invisible_windows() {
    let f = fixture();
    invisible(&f);
    let r = make_rule("rustdesk");
    let e = f.build(engine_set(vec![r.clone()]));
    assert_eq!(0, e.apply_rule(&r, [1], &Cancellation::default()));
    assert!(f.s.calls().is_empty());
}

#[test]
fn a_visible_window_with_no_title_still_gets_placed() {
    let f = fixture();
    f.s.set_observed_bounds(1, right().work_area);
    f.probe
        .windows
        .lock()
        .unwrap()
        .get_mut(&1)
        .unwrap()
        .title
        .clear();
    let e = f.build(engine_set(vec![make_rule("rustdesk")]));
    assert_eq!(ApplyResult::Applied, handle(&e, 1));
}

#[test]
fn a_visible_popup_owned_by_the_app_is_ignored_even_though_it_matches() {
    let f = fixture();
    f.s.edit(1, |w| {
        w.bounds = Rect::new(1551, 795, 1737, 1013);
        w.owned = true;
    });
    {
        let mut ws = f.probe.windows.lock().unwrap();
        let w = ws.get_mut(&1).unwrap();
        w.title.clear();
        w.is_application_window = false;
    }
    let e = f.build(engine_set(vec![make_rule("rustdesk")]));
    assert_eq!(ApplyResult::Ignored, handle(&e, 1));
    assert!(f.s.calls().is_empty());
    assert!(e.log.recent().is_empty());
}

#[test]
fn a_destroyed_window_is_forgotten_so_a_recycled_handle_is_placed_again() {
    let f = fixture();
    f.s.set_observed_bounds(1, right().work_area);
    let e = f.build(engine_set(vec![make_rule("rustdesk")]));
    assert_eq!(ApplyResult::Applied, handle(&e, 1));
    assert_eq!(ApplyResult::Ignored, handle(&e, 1));
    e.forget(1);
    assert_eq!(ApplyResult::Applied, handle(&e, 1));
}

#[test]
fn apply_first_places_again_when_the_pid_is_recycled_by_a_new_instance() {
    let f = fixture();
    f.s.set_observed_bounds(1, right().work_area);
    let mut r = make_rule("rustdesk");
    r.apply = ApplyMode::First;
    let e = f.build(engine_set(vec![r]));
    assert_eq!(ApplyResult::Applied, handle(&e, 1));
    f.add(2, CURRENT);
    assert_eq!(ApplyResult::Ignored, handle(&e, 2));
    f.probe
        .ticks
        .store(999, std::sync::atomic::Ordering::SeqCst);
    f.add(3, right().work_area);
    assert_eq!(ApplyResult::Applied, handle(&e, 3));
}

#[derive(Default)]
struct StubProbe {
    windows: Mutex<std::collections::HashMap<isize, WindowInfo>>,
    ticks: std::sync::atomic::AtomicI64,
    inset: std::sync::atomic::AtomicI32,
    fail: std::sync::atomic::AtomicBool,
}
impl WindowDescriber for StubProbe {
    fn describe(&self, h: isize) -> Result<Option<WindowInfo>> {
        if self.fail.load(std::sync::atomic::Ordering::SeqCst) {
            Err(Error::System("boom".into()))
        } else {
            Ok(self.windows.lock().unwrap().get(&h).cloned())
        }
    }
    fn start_ticks_of(&self, _: u32) -> i64 {
        self.ticks.load(std::sync::atomic::Ordering::SeqCst)
    }
    fn measure_content_inset(&self, _: isize) -> i32 {
        self.inset.load(std::sync::atomic::Ordering::SeqCst)
    }
}
struct Fixture {
    dir: tempfile::TempDir,
    s: Arc<FakeWindowSystem>,
    probe: Arc<StubProbe>,
}
fn fixture() -> Fixture {
    let dir = tempdir().unwrap();
    let s = Arc::new(FakeWindowSystem::default());
    let probe = Arc::new(StubProbe::default());
    probe.ticks.store(1, std::sync::atomic::Ordering::SeqCst);
    let f = Fixture { dir, s, probe };
    f.add(1, CURRENT);
    f
}
impl Fixture {
    fn add(&self, h: isize, bounds: Rect) {
        self.s.add(h, CURRENT, OVERLAPPED);
        self.s.set_observed_bounds(h, bounds);
        self.probe.windows.lock().unwrap().insert(h, describe(h));
    }
    fn build(&self, set: RuleSet) -> RuleEngine {
        let placer = WindowPlacer {
            system: self.s.clone(),
            styles: Arc::new(Mutex::new(StyleStore::new(
                self.dir.path().join("borderless.json"),
            ))),
        };
        let e = RuleEngine::new(
            self.probe.clone(),
            registry(),
            placer,
            RetryScheduler {
                system: self.s.clone(),
                delay: Arc::new(FakeDelay::default()),
            },
            Arc::new(ApplyLog::default()),
        );
        e.update_rules(set);
        e
    }
}
fn describe(h: isize) -> WindowInfo {
    WindowInfo {
        handle: h,
        process_id: 100,
        command_line: Some("--connect 1".into()),
        title: "RustDesk".into(),
        bounds: CURRENT,
        current_state: WindowState::Normal,
        ..rustdesk()
    }
}
fn make_rule(name: &str) -> Rule {
    let mut r = rule(name);
    r.criteria.exe = rustdesk().exe_path;
    r.place.state = WindowState::Maximized;
    r.retry_ms = Some(vec![0]);
    r
}
fn normal_rule(rect: Rect, bleed: Option<i32>) -> Rule {
    let mut r = make_rule("n");
    r.place.state = WindowState::Normal;
    r.place.rect = Some(rect);
    r.bleed = bleed;
    r
}
fn engine_set(rules: Vec<Rule>) -> RuleSet {
    let mut s = set_with(rule(""));
    s.rules = rules;
    s.monitors.push((
        "fantasma".into(),
        MonitorAlias {
            path: disconnected().id.0,
            label: "No conectado".into(),
        },
    ));
    s
}
fn handle(e: &RuleEngine, h: isize) -> ApplyResult {
    e.handle(h, &Cancellation::default(), false)
}
fn invisible(f: &Fixture) {
    f.s.edit(1, |w| {
        w.bounds = Rect::new(560, 224, 1360, 824);
        w.visible = false;
    });
    let mut ws = f.probe.windows.lock().unwrap();
    let w = ws.get_mut(&1).unwrap();
    w.title.clear();
    w.is_visible = false;
    w.is_application_window = false;
}
