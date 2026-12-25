use crate::support::*;

#[test]
fn yaml_preserves_scalar_spelling_like_yaml_dot_net() {
    let set=parse("version: 1\nrules:\n  - name: 001\n    enabled: False\n    match:\n      exe: ~\n    place:\n      monitor: 001\n      state: normal\n      rect: [' +0 ', ' 0 ', ' 100 ', ' 50 ']\n").unwrap();
    assert_eq!("001", set.rules[0].name);
    assert!(set.rules[0].enabled);
    assert_eq!(Some("~"), set.rules[0].criteria.exe.as_deref());
    assert_eq!(["001"], set.rules[0].place.monitor_aliases.as_slice());
    assert_eq!(Some(Rect::new(0, 0, 100, 50)), set.rules[0].place.rect);
}

#[test]
fn yaml_anchors_resolve_without_losing_scalar_spelling() {
    let set=parse("version: 2\nrules:\n  - name: uno\n    match: &criteria\n      title: 001\n    place: &placement\n      monitor: benq\n      state: normal\n  - name: dos\n    match: *criteria\n    place: *placement\n").unwrap();
    assert_eq!(2, set.rules.len());
    assert_eq!(Some("001"), set.rules[1].criteria.title.as_deref());
    assert_eq!(set.rules[0].place, set.rules[1].place);
}

#[test]
fn update_without_a_change_preserves_every_byte() {
    let d = tempdir().unwrap();
    let p = d.path().join("rules.yaml");
    let bytes = b"# comentario del usuario\r\nversion: 1\r\nrules: []\r\n";
    std::fs::write(&p, bytes).unwrap();
    update(&p, |_| Ok(None)).unwrap();
    assert_eq!(bytes.as_slice(), std::fs::read(&p).unwrap());
    assert!(!d.path().join("rules.yaml.bak").exists());
}

#[test]
fn concurrent_updates_preserve_each_writers_rule() {
    let d = tempdir().unwrap();
    let path = d.path().join("rules.yaml");
    std::fs::write(&path, "version: 1\nrules: []\n").unwrap();
    let barrier = Arc::new(std::sync::Barrier::new(4));
    let (tx, rx) = std::sync::mpsc::channel();
    for i in 0..4 {
        let path = path.clone();
        let barrier = barrier.clone();
        let tx = tx.clone();
        std::thread::spawn(move || {
            barrier.wait();
            let result = update(&path, |current| {
                let mut next = current.clone();
                next.rules.push(rule(&format!("regla {i}")));
                Ok(Some(next))
            });
            let _ = tx.send(result.map(|_| ()));
        });
    }
    for _ in 0..4 {
        rx.recv_timeout(std::time::Duration::from_secs(15))
            .unwrap()
            .unwrap();
    }
    let set = load(&path).unwrap();
    assert_eq!(4, set.rules.len());
    for i in 0..4 {
        assert!(set.rules.iter().any(|r| r.name == format!("regla {i}")));
    }
}

#[test]
fn styles_reject_yaml_and_wrong_numeric_types_in_json() {
    let d = tempdir().unwrap();
    let p = d.path().join("styles.json");
    for text in [
        "[{Handle: 1, ProcessId: 2, ProcessStartTicks: 3, OriginalStyle: 4}]",
        r#"[{"Handle":"1","ProcessId":2,"ProcessStartTicks":3,"OriginalStyle":4}]"#,
    ] {
        std::fs::write(&p, text).unwrap();
        let mut store = StyleStore::new(&p);
        store.load().unwrap();
        assert!(store.all().is_empty());
    }
}

#[test]
fn rendering_matches_the_windows_format_byte_for_byte() {
    let mut r = Rule::new(
        "¡Aplicación 🎉!",
        MatchCriteria {
            exe: Some(r"C:\Apps\app.exe".into()),
            ..Default::default()
        },
        RulePlacement {
            monitor_aliases: vec!["benq".into()],
            state: WindowState::Normal,
            rect: Some(Rect::new(0, 0, 100, 50)),
        },
    );
    r.bleed = Some(0);
    let expected = "  - name: \"¡Aplicación 🎉!\"\r\n    match:\r\n      exe: \"C:\\\\Apps\\\\app.exe\"\r\n    place:\r\n      monitor: benq\r\n      state: normal\r\n      rect: [0, 0, 100, 50]\r\n    bleed: 0\r\n";
    assert_eq!(expected.as_bytes(), render_rule(&r).as_bytes());
}
