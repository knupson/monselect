use crate::support::*;

#[test]
fn revert_discards_a_record_when_the_pid_changed_without_setting_style() {
    let f = fixture();
    f.apply(true, 0);
    f.s.edit(1234, |w| w.process_id = 99);
    let before = f.s.calls();
    assert!(!f.p.revert(1234).unwrap());
    assert_eq!(before, f.s.calls());
    assert!(f.styles.lock().unwrap().get(1234).is_none());
}

#[test]
fn revert_discards_a_record_when_start_ticks_changed_without_setting_style() {
    let f = fixture();
    f.apply(true, 0);
    f.s.edit(1234, |w| w.process_start_ticks = 99);
    let before = f.s.calls();
    assert!(!f.p.revert(1234).unwrap());
    assert_eq!(before, f.s.calls());
    assert!(f.styles.lock().unwrap().get(1234).is_none());
}

#[test]
fn revert_restores_only_removed_bits_and_preserves_current_style() {
    let f = fixture();
    f.apply(true, 0);
    f.s.edit(1234, |w| {
        w.style |= style::VISIBLE | style::POPUP;
        w.style &= !style::SYS_MENU;
    });
    let current = f.s.window(1234).style;
    assert!(f.p.revert(1234).unwrap());
    assert_eq!(
        (current & !BORDERLESS_STYLE_MASK) | (OVERLAPPED & BORDERLESS_STYLE_MASK),
        f.s.window(1234).style
    );
}

#[test]
fn revert_all_persists_discarded_process_identities() {
    let f = fixture();
    f.apply(true, 0);
    f.s.edit(1234, |w| w.process_id = 99);
    assert_eq!(0, f.p.revert_all().unwrap());
    let mut store = StyleStore::new(&f.styles.lock().unwrap().path);
    store.load().unwrap();
    assert!(store.all().is_empty());
}

#[test]
fn maximized_sets_placement_without_calling_set_style_directly() {
    let f = fixture();
    f.apply(false, 0);
    assert_eq!(OVERLAPPED | style::MAXIMIZE, f.s.window(1234).style);
    assert!(f.s.calls().iter().any(|c| c.starts_with("SetPlacement(")));
    assert!(!f.s.calls().iter().any(|c| c.starts_with("SetStyle(")));
}

#[test]
fn borderless_strips_the_frame_before_setting_placement() {
    let f = fixture();
    f.apply(true, 0);
    let calls = f.s.calls();
    let s = calls
        .iter()
        .position(|c| c.starts_with("SetStyle("))
        .unwrap();
    let frame = calls
        .iter()
        .position(|c| c.starts_with("ApplyFrameChange("))
        .unwrap();
    let p = calls
        .iter()
        .position(|c| c.starts_with("SetPlacement("))
        .unwrap();
    assert!(frame > s && p > frame, "{calls:?}");
}

#[test]
fn borderless_leaves_the_window_without_caption_or_thickframe() {
    let f = fixture();
    f.apply(true, 0);
    assert!(is_borderless(f.s.window(1234).style));
}

#[test]
fn borderless_records_the_original_style_for_reverting() {
    let f = fixture();
    f.p.apply(
        1234,
        23340,
        638000000000,
        &target(ShowCommand::Maximized, true),
        0,
    )
    .unwrap();
    let store = f.styles.lock().unwrap();
    assert!(store.get(1234).is_some());
    let r = store.get(1234).unwrap();
    assert_eq!(OVERLAPPED, r.original_style);
    assert_eq!(23340, r.process_id);
}

#[test]
fn applying_borderless_twice_keeps_the_first_original_style() {
    let f = fixture();
    f.apply(true, 0);
    f.apply(true, 0);
    assert_eq!(
        OVERLAPPED,
        f.styles.lock().unwrap().get(1234).unwrap().original_style
    );
}

#[test]
fn revert_restores_the_original_style_and_clears_the_record() {
    let f = fixture();
    f.apply(true, 0);
    assert!(f.p.revert(1234).unwrap());
    assert_eq!(OVERLAPPED | style::MAXIMIZE, f.s.window(1234).style);
    assert!(f.styles.lock().unwrap().get(1234).is_none());
}

#[test]
fn revert_on_an_untouched_window_reports_that_it_did_nothing() {
    let f = fixture();
    assert!(!f.p.revert(1234).unwrap());
}

#[test]
fn minimized_moves_the_window_before_minimising_it() {
    let f = fixture();
    f.p.apply(1234, 1, 1, &target(ShowCommand::Minimized, false), 0)
        .unwrap();
    assert_eq!(
        Rect::new(3100, 200, 3900, 800),
        f.s.window(1234).normal_position
    );
    assert_eq!(ShowCommand::Minimized, f.s.window(1234).show_cmd);
}

#[test]
fn bleed_expands_the_wanted_rect_on_all_four_sides_before_the_dwm_conversion() {
    let f = fixture();
    normal_place(&f, 1);
    assert_eq!(
        Rect::new(1919, -843, 3001, 103),
        f.s.window(1234).normal_position
    );
}

#[test]
fn zero_bleed_leaves_the_wanted_rect_untouched() {
    let f = fixture();
    normal_place(&f, 0);
    assert_eq!(
        Rect::new(1920, -842, 3000, 102),
        f.s.window(1234).normal_position
    );
}

#[test]
fn bleed_and_the_dwm_frame_conversion_compose_instead_of_one_overriding_the_other() {
    let f = fixture();
    f.s.edit(1234, |w| w.frame_inset = 7);
    normal_place(&f, 1);
    assert_eq!(
        Rect::new(1912, -843, 3008, 110),
        f.s.window(1234).normal_position
    );
}

#[test]
fn applying_to_a_dead_handle_does_nothing_instead_of_throwing() {
    let f = fixture();
    f.p.apply(9999, 1, 1, &target(ShowCommand::Maximized, false), 0)
        .unwrap();
    assert!(f.s.calls().is_empty());
}

#[test]
fn reverting_a_dead_window_preserves_the_record_for_later_recovery() {
    let f = fixture();
    f.apply(true, 0);
    assert!(f.styles.lock().unwrap().get(1234).is_some());
    f.s.remove(1234);
    assert!(!f.p.revert(1234).unwrap());
    assert!(f.styles.lock().unwrap().get(1234).is_some());
}

#[test]
fn revert_all_restores_every_live_borderless_window_and_reports_how_many() {
    let f = fixture();
    two_borderless(&f);
    assert_eq!(2, f.p.revert_all().unwrap());
    assert!(f.styles.lock().unwrap().get(1234).is_none());
    assert!(f.styles.lock().unwrap().get(5678).is_none());
    assert_eq!(OVERLAPPED | style::MAXIMIZE, f.s.window(1234).style);
    assert_eq!(OVERLAPPED | style::MAXIMIZE, f.s.window(5678).style);
}

#[test]
fn revert_all_discards_records_for_windows_that_no_longer_exist() {
    let f = fixture();
    two_borderless(&f);
    f.s.remove(1234);
    assert_eq!(1, f.p.revert_all().unwrap());
    assert!(f.styles.lock().unwrap().get(1234).is_none());
    assert!(f.styles.lock().unwrap().get(5678).is_none());
}

#[test]
fn revert_all_persists_the_cleared_store_to_disk() {
    let f = fixture();
    f.apply(true, 0);
    f.p.revert_all().unwrap();
    let mut reloaded = StyleStore::new(f.dir.path().join("borderless.json"));
    reloaded.load().unwrap();
    assert!(reloaded.get(1234).is_none());
}

#[test]
fn revert_all_on_an_empty_store_does_nothing_and_reports_zero() {
    let f = fixture();
    assert_eq!(0, f.p.revert_all().unwrap());
}

#[test]
fn an_already_maximized_window_is_restored_onto_the_target_before_maximizing() {
    let f = fixture();
    f.s.edit(1234, |w| w.style |= style::MAXIMIZE);
    f.apply(false, 0);
    let restore = Rect::new(3100, 200, 3900, 800);
    assert_eq!(
        vec![
            format!("SetPlacement(1234,Normal,{restore})"),
            format!("SetPlacement(1234,Maximized,{restore})")
        ],
        placements(&f)
    );
}

#[test]
fn a_window_that_is_not_maximized_is_placed_with_a_single_call() {
    let f = fixture();
    f.apply(false, 0);
    assert_eq!(1, placements(&f).len());
}

#[test]
fn an_already_maximized_window_going_borderless_is_also_restored_first() {
    let f = fixture();
    f.s.edit(1234, |w| w.style |= style::MAXIMIZE);
    f.apply(true, 0);
    assert_eq!(2, placements(&f).len());
}

#[test]
fn an_already_maximized_window_that_is_already_on_the_target_takes_one_call() {
    let f = fixture();
    f.s.edit(1234, |w| w.style |= style::MAXIMIZE);
    let mut t = target(ShowCommand::Maximized, false);
    t.expected_bounds = Rect::new(0, 0, 1920, 1048);
    f.p.apply(1234, 1, 1, &t, 0).unwrap();
    assert_eq!(1, placements(&f).len());
}

#[test]
fn an_already_maximized_window_asked_to_go_normal_still_takes_one_call() {
    let f = fixture();
    f.s.edit(1234, |w| w.style |= style::MAXIMIZE);
    f.p.apply(1234, 1, 1, &target(ShowCommand::Normal, false), 0)
        .unwrap();
    assert_eq!(1, placements(&f).len());
}

#[test]
fn a_window_that_is_not_visible_is_never_touched() {
    let f = fixture();
    f.s.edit(1234, |w| w.visible = false);
    f.apply(false, 0);
    assert!(f.s.calls().is_empty());
}

#[test]
fn an_invisible_window_is_not_stripped_of_its_borders_either() {
    let f = fixture();
    f.s.edit(1234, |w| w.visible = false);
    f.apply(true, 0);
    assert!(f.s.calls().is_empty());
    assert_eq!(OVERLAPPED, f.s.window(1234).style);
}

struct Fixture {
    s: Arc<FakeWindowSystem>,
    styles: Arc<Mutex<StyleStore>>,
    p: WindowPlacer,
    dir: tempfile::TempDir,
}
fn fixture() -> Fixture {
    let dir = tempdir().unwrap();
    let s = Arc::new(FakeWindowSystem::default());
    s.add(1234, CURRENT, OVERLAPPED);
    let styles = Arc::new(Mutex::new(StyleStore::new(
        dir.path().join("borderless.json"),
    )));
    let p = WindowPlacer {
        system: s.clone(),
        styles: styles.clone(),
    };
    Fixture { s, styles, p, dir }
}
impl Fixture {
    fn apply(&self, strip: bool, bleed: i32) {
        self.p
            .apply(1234, 1, 1, &target(ShowCommand::Maximized, strip), bleed)
            .unwrap();
    }
}
fn target(show_cmd: ShowCommand, strip_borders: bool) -> TargetPlacement {
    TargetPlacement {
        show_cmd,
        normal_position: Rect::new(3100, 200, 3900, 800),
        strip_borders,
        expected_bounds: right().work_area,
    }
}
fn normal_place(f: &Fixture, bleed: i32) {
    let mut t = target(ShowCommand::Normal, false);
    t.normal_position = Rect::new(1920, -842, 3000, 102);
    f.p.apply(1234, 1, 1, &t, bleed).unwrap();
}
fn two_borderless(f: &Fixture) {
    f.s.add(5678, Rect::new(200, 200, 1000, 800), OVERLAPPED);
    f.s.edit(5678, |w| {
        w.process_id = 2;
        w.process_start_ticks = 2;
    });
    f.apply(true, 0);
    f.p.apply(5678, 2, 2, &target(ShowCommand::Maximized, true), 0)
        .unwrap();
}
fn placements(f: &Fixture) -> Vec<String> {
    f.s.calls()
        .into_iter()
        .filter(|c| c.starts_with("SetPlacement"))
        .collect()
}
