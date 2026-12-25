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

#[test]
fn missing_rules_load_as_an_empty_set() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("rules.yaml");
    assert_eq!(RuleSet::default(), load(&path).unwrap());
    assert!(!path.exists());
    assert!(load(dir.path()).is_err());
}

#[test]
fn invalid_utf8_styles_are_discarded_and_clear_existing_records() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("borderless.json");
    let mut store = StyleStore::new(&path);
    store.remember(BorderlessRecord {
        handle: 1,
        process_id: 2,
        process_start_ticks: 3,
        original_style: 4,
    });
    std::fs::write(&path, [b'[', 0xff, b']']).unwrap();
    store.load().unwrap();
    assert!(store.all().is_empty());
    // .NET reemplaza bytes inválidos incluso dentro de propiedades desconocidas.
    let mut bytes = br#"[{"Handle":7,"unknown":""#.to_vec();
    bytes.push(0xff);
    bytes.extend_from_slice(br#""}]"#);
    std::fs::write(&path, bytes).unwrap();
    store.load().unwrap();
    assert_eq!(7, store.all()[0].handle);
}

#[test]
fn unicode_monitor_aliases_keep_the_first_key_and_last_value() {
    let set = parse("monitors:\n  \u{e1}rea:\n    path: first\n  \u{c1}REA:\n    path: last\n    label: final\nrules: []\n").unwrap();
    assert_eq!(1, set.monitors.len());
    assert_eq!("\u{e1}rea", set.monitors[0].0);
    assert_eq!("last", set.monitor("\u{c1}rEa").unwrap().path);
    assert_eq!("final", set.monitor("\u{e1}rea").unwrap().label);
}

#[test]
fn dotnet_lookaround_and_backreferences_match_and_validate() {
    for (pattern, yes, no) in [
        (r"^(?!PopupMessageWindow).*", "Editor", "PopupMessageWindow"),
        (r"^(word) \1$", "word word", "word other"),
        (
            r"(?<=Editor )document(?=!)",
            "Editor document!",
            "Editor document?",
        ),
    ] {
        let mut r = rule("regex");
        r.criteria.title = Some(pattern.into());
        assert!(validate(&r, &set_with(r.clone())).is_empty(), "{pattern}");
        let mut w = rustdesk();
        w.title = yes.into();
        assert!(matches(&r, &w), "{pattern}");
        w.title = no.into();
        assert!(!matches(&r, &w), "{pattern}");
    }
}

#[test]
fn dotnet_dollar_accepts_a_final_newline_without_changing_the_subject() {
    for pattern in [r"^Editor$", r"^Editor$(?=\n)", r"(?m)^Editor$"] {
        let mut r = rule("regex");
        r.criteria.title = Some(pattern.into());
        let mut w = rustdesk();
        w.title = "Editor\n".into();
        assert!(matches(&r, &w), "{pattern}");
        w.title = "Editor\r\n".into();
        assert!(!matches(&r, &w), "{pattern}");
    }
    for (pattern, title) in [
        (r"^Editor\$$", "Editor$\n"),
        (r"^Editor[$]$", "Editor$\n"),
        (r"^Editor\z", "Editor\n"),
    ] {
        let mut r = rule("regex");
        r.criteria.title = Some(pattern.into());
        let mut w = rustdesk();
        w.title = title.into();
        assert_eq!(pattern != r"^Editor\z", matches(&r, &w), "{pattern}");
    }
}

#[test]
fn real_claude_slash_wrapped_exe_regex_matches() {
    let mut r = rule("Claude");
    r.criteria.exe = Some(
        r"/^C:\\Program Files\\WindowsApps\\Claude_[\d.]+_x64__pzs8sxrjxfjjc\\app\\claude\.exe$/"
            .into(),
    );
    let mut w = rustdesk();
    w.exe_path = Some(
        r"c:\Program Files\WindowsApps\Claude_1.2.3.4_x64__pzs8sxrjxfjjc\app\claude.exe".into(),
    );
    assert!(matches(&r, &w));
    w.exe_path = w.exe_path.map(|s| s.replace("x64", "arm64"));
    assert!(!matches(&r, &w));
}

#[test]
fn catastrophic_backtracking_returns_no_match() {
    let mut r = rule("regex");
    r.criteria.title = Some(r"^(a+)+$".into());
    let mut w = rustdesk();
    w.title = format!("{}!", "a".repeat(100));
    assert!(!matches(&r, &w));
}

#[test]
fn dollar_rewrite_preserves_verbose_scopes_comments_and_literals() {
    for (pattern, title) in [
        ("(?x)# [\n^Editor$", "Editor\n"),
        ("(?x:# [\n)^Editor$", "Editor\n"),
        (r"(?x)(?-x:^#Editor$)", "#Editor\n"),
        (r"^Editor(?# [$)$", "Editor\n"),
        (r"^#Editor$", "#Editor\n"),
        (r"^Editor[^$]$", "Editor!\n"),
    ] {
        let mut r = rule("regex");
        r.criteria.title = Some(pattern.into());
        let mut w = rustdesk();
        w.title = title.into();
        assert!(matches(&r, &w), "{pattern}");
        w.title.push('!');
        assert!(!matches(&r, &w), "{pattern}");
    }
}
