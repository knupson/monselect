use crate::support::*;

#[test]
fn seeds_one_alias_per_connected_monitor() {
    assert_eq!(
        4,
        seed(&FakeMonitorSystem::default().get_monitors())
            .monitors
            .len()
    );
}

#[test]
fn aliases_are_short_lowercase_and_unique() {
    let s = seed(&FakeMonitorSystem::default().get_monitors());
    for (a, _) in &s.monitors {
        assert_eq!(a.to_lowercase(), *a);
    }
    assert_eq!(
        s.monitors.len(),
        s.monitors
            .iter()
            .map(|(a, _)| a)
            .collect::<std::collections::HashSet<_>>()
            .len()
    );
}

#[test]
fn the_primary_monitor_is_aliased_primary() {
    let s = seed(&FakeMonitorSystem::default().get_monitors());
    assert!(s.monitor("primary").is_some());
    assert_eq!(primary().id.0, s.monitor("primary").unwrap().path);
}

#[test]
fn each_alias_carries_the_full_device_path() {
    for (_, m) in seed(&FakeMonitorSystem::default().get_monitors()).monitors {
        assert!(m.path.contains("DISPLAY#"));
    }
}

#[test]
fn the_seed_has_no_rules() {
    assert!(
        seed(&FakeMonitorSystem::default().get_monitors())
            .rules
            .is_empty()
    );
}

#[test]
fn a_fresh_config_is_born_with_monitor_relative_rects() {
    assert_eq!(
        2,
        seed(&FakeMonitorSystem::default().get_monitors()).version
    );
}

#[test]
fn seeding_with_no_monitors_yields_an_empty_set() {
    assert!(seed(&[]).monitors.is_empty());
}
