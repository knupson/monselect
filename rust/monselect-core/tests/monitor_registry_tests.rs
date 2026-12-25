use crate::support::*;

#[test]
fn resolves_a_connected_monitor_by_device_path() {
    let found = registry().resolve(&right().id, IfMissing::Skip, Rect::new(0, 0, 100, 100));
    assert!(found.is_some());
    assert_eq!(r"\\.\DISPLAY4", found.unwrap().gdi_name);
}

#[test]
fn device_paths_compare_case_insensitively() {
    assert!(
        registry()
            .resolve(
                &MonitorId(right().id.0.to_uppercase()),
                IfMissing::Skip,
                Rect::default()
            )
            .is_some()
    );
}

#[test]
fn skip_returns_null_when_the_monitor_is_absent() {
    assert!(
        registry()
            .resolve(
                &disconnected().id,
                IfMissing::Skip,
                Rect::new(0, 0, 100, 100)
            )
            .is_none()
    );
}

#[test]
fn primary_policy_falls_back_to_the_primary_monitor() {
    let found = registry().resolve(
        &disconnected().id,
        IfMissing::Primary,
        Rect::new(0, 0, 100, 100),
    );
    assert!(found.is_some());
    assert!(found.unwrap().is_primary);
}

#[test]
fn nearest_policy_picks_the_monitor_closest_to_the_anchor() {
    let found = registry().resolve(
        &disconnected().id,
        IfMissing::Nearest,
        Rect::new(4000, 400, 4400, 700),
    );
    assert!(found.is_some());
    assert_eq!(r"\\.\DISPLAY4", found.unwrap().gdi_name);
}

#[test]
fn nearest_policy_handles_anchors_in_negative_coordinate_space() {
    let found = registry().resolve(
        &disconnected().id,
        IfMissing::Nearest,
        Rect::new(200, -900, 600, -600),
    );
    assert!(found.is_some());
    assert_eq!(r"\\.\DISPLAY2", found.unwrap().gdi_name);
}

#[test]
fn primary_returns_the_flagged_monitor() {
    assert_eq!(r"\\.\DISPLAY1", registry().primary().unwrap().gdi_name);
}

#[test]
fn primary_returns_null_when_no_monitor_is_flagged() {
    assert!(
        MonitorRegistry::new(Arc::new(FakeMonitorSystem(vec![right()])))
            .primary()
            .is_none()
    );
}

#[test]
fn resolves_a_monitor_whose_adapter_instance_changed() {
    let found = registry().resolve(&changed(&right()), IfMissing::Skip, Rect::default());
    assert!(found.is_some());
    assert_eq!(r"\\.\DISPLAY4", found.unwrap().gdi_name);
}

#[test]
fn reports_when_the_match_came_from_the_stable_key_and_not_from_the_path() {
    let r = registry().resolve_detailed(&changed(&right()), IfMissing::Skip, Rect::default());
    assert_eq!(MonitorMatch::StableKey, r.matched);
    assert_eq!(r"\\.\DISPLAY4", r.monitor.unwrap().gdi_name);
}

#[test]
fn reports_an_exact_path_match_as_exact() {
    assert_eq!(
        MonitorMatch::Exact,
        registry()
            .resolve_detailed(&right().id, IfMissing::Skip, Rect::default())
            .matched
    );
}

#[test]
fn an_exact_path_wins_over_another_monitor_with_the_same_stable_key() {
    let twin = MonitorInfo {
        id: changed(&right()),
        gdi_name: r"\\.\DISPLAY8".into(),
        ..right()
    };
    let registry = MonitorRegistry::new(Arc::new(FakeMonitorSystem(vec![twin, right()])));
    let r = registry.resolve_detailed(&right().id, IfMissing::Skip, Rect::default());
    assert_eq!(MonitorMatch::Exact, r.matched);
    assert_eq!(r"\\.\DISPLAY4", r.monitor.unwrap().gdi_name);
}

#[test]
fn two_connected_monitors_with_the_same_stable_key_are_treated_as_absent() {
    let r = tied(false).resolve_detailed(&right().id, IfMissing::Skip, Rect::default());
    assert_eq!(MonitorMatch::None, r.matched);
    assert!(r.monitor.is_none());
}

#[test]
fn a_stable_key_tie_still_honours_the_if_missing_policy() {
    let r = tied(true).resolve_detailed(&right().id, IfMissing::Primary, Rect::default());
    assert_eq!(MonitorMatch::Fallback, r.matched);
    assert!(r.monitor.unwrap().is_primary);
}

#[test]
fn a_path_without_a_stable_key_only_matches_exactly() {
    let r = registry().resolve_detailed(
        &MonitorId("display4".into()),
        IfMissing::Skip,
        Rect::default(),
    );
    assert_eq!(MonitorMatch::None, r.matched);
    assert!(r.monitor.is_none());
}

#[test]
fn reports_a_policy_fallback_as_fallback() {
    assert_eq!(
        MonitorMatch::Fallback,
        registry()
            .resolve_detailed(&disconnected().id, IfMissing::Primary, Rect::default())
            .matched
    );
}

fn changed(m: &MonitorInfo) -> MonitorId {
    MonitorId(m.id.0.replace("1&aaaa&0", "7&14843091&0"))
}
fn tied(primary_too: bool) -> MonitorRegistry {
    let mut ms = vec![
        MonitorInfo {
            id: changed(&right()),
            ..right()
        },
        MonitorInfo {
            id: MonitorId(r"\\?\DISPLAY#BNQ7820#9&bbbb&0&UID268#{guid}".into()),
            gdi_name: r"\\.\DISPLAY8".into(),
            ..right()
        },
    ];
    if primary_too {
        ms.insert(0, primary());
    }
    MonitorRegistry::new(Arc::new(FakeMonitorSystem(ms)))
}
