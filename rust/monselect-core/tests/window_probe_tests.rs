use crate::support::*;

#[test]
fn a_window_we_made_borderless_is_still_an_application_window() {
    let d = tempdir().unwrap();
    let system = Arc::new(FakeWindowSystem::default());
    system.add(1, Rect::new(0, 0, 800, 600), 0x95000000);
    let mut styles = StyleStore::new(d.path().join("styles.json"));
    styles.remember(BorderlessRecord {
        handle: 1,
        process_id: 0,
        process_start_ticks: 0,
        original_style: 0x95cf0000,
    });
    let info = WindowProbe::new(system, Some(Arc::new(Mutex::new(styles))))
        .describe(1)
        .unwrap();
    assert!(info.is_some());
    assert!(info.unwrap().is_application_window);
}

#[test]
fn without_that_record_the_same_window_is_an_auxiliary() {
    let system = Arc::new(FakeWindowSystem::default());
    system.add(1, Rect::new(0, 0, 800, 600), 0x95000000);
    let info = WindowProbe::new(system, None).describe(1).unwrap();
    assert!(info.is_some());
    assert!(!info.unwrap().is_application_window);
}

#[test]
fn a_record_from_another_process_instance_does_not_count() {
    let d = tempdir().unwrap();
    let system = Arc::new(FakeWindowSystem::default());
    system.add(1, Rect::new(0, 0, 800, 600), 0x95000000);
    let mut styles = StyleStore::new(d.path().join("styles.json"));
    styles.remember(BorderlessRecord {
        handle: 1,
        process_id: 0,
        process_start_ticks: 123456789,
        original_style: 0x95cf0000,
    });
    let info = WindowProbe::new(system, Some(Arc::new(Mutex::new(styles))))
        .describe(1)
        .unwrap();
    assert!(info.is_some());
    assert!(!info.unwrap().is_application_window);
}
