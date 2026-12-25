use crate::support::*;

#[test]
fn finds_the_alias_declared_for_a_monitor_id() {
    let path = r"\\?\DISPLAY#BNQ7820#7&1a2b3c4d&0&UID268#{guid}";
    let s = alias_set(path);
    assert_eq!(Some("benq"), s.alias_for(&MonitorId(path.into())));
}

#[test]
fn the_lookup_is_case_insensitive_like_monitor_id_equality() {
    let s = alias_set(r"\\?\DISPLAY#BNQ7820#7&1a2b3c4d&0&UID268#{guid}");
    assert_eq!(
        Some("benq"),
        s.alias_for(&MonitorId(
            r"\\?\DISPLAY#bnq7820#7&1A2B3C4D&0&uid268#{GUID}".into()
        ))
    );
}

#[test]
fn an_unknown_monitor_returns_null() {
    let s = alias_set(r"\\?\DISPLAY#BNQ7820#7&1a2b3c4d&0&UID268#{guid}");
    assert!(
        s.alias_for(&MonitorId(
            r"\\?\DISPLAY#NOPE0000#1&aaaa&0&UID999#{guid}".into()
        ))
        .is_none()
    );
}

fn alias_set(path: &str) -> RuleSet {
    RuleSet {
        monitors: vec![(
            "benq".into(),
            MonitorAlias {
                path: path.into(),
                label: "benq".into(),
            },
        )],
        ..Default::default()
    }
}
