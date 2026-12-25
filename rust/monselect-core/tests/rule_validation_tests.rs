use crate::support::*;

#[test]
fn a_well_formed_rule_has_no_errors() {
    let r = rule("n");
    assert!(validate(&r, &set_with(r.clone())).is_empty());
}

#[test]
fn an_unknown_monitor_alias_is_reported_by_name() {
    let mut r = rule("n");
    r.place.monitor_aliases = vec!["typo".into()];
    assert!(
        validate(&r, &set_with(r.clone()))
            .iter()
            .any(|e| e.contains("typo"))
    );
}

#[test]
fn an_invalid_title_regex_is_reported() {
    let mut r = rule("n");
    r.criteria.title = Some("(unclosed".into());
    assert!(
        validate(&r, &set_with(r.clone()))
            .iter()
            .any(|e| e.contains("regex"))
    );
}

#[test]
fn a_valid_title_regex_has_no_error() {
    let mut r = rule("n");
    r.criteria.title = Some(r"^WK-\d+$".into());
    assert!(validate(&r, &set_with(r.clone())).is_empty());
}

#[test]
fn rotate_with_fewer_than_two_monitors_is_rejected() {
    let mut r = rule("n");
    r.apply = ApplyMode::Rotate;
    assert!(
        validate(&r, &set_with(r.clone()))
            .iter()
            .any(|e| e.contains("rotate"))
    );
}

#[test]
fn rotate_with_two_or_more_monitors_is_accepted() {
    let mut r = rule("n");
    r.apply = ApplyMode::Rotate;
    r.place.monitor_aliases = vec!["benq".into(), "vertical".into()];
    assert!(validate(&r, &set_with(r.clone())).is_empty());
}

#[test]
fn an_inverted_rect_is_rejected_with_the_yaml_store_message() {
    let mut r = rule("n");
    r.place.state = WindowState::Normal;
    r.place.rect = Some(Rect::new(100, 0, 50, 200));
    assert!(
        validate(&r, &set_with(r.clone()))
            .iter()
            .any(|e| e.contains("right") && e.contains("left"))
    );
}

#[test]
fn a_well_formed_rect_has_no_error() {
    let mut r = rule("n");
    r.place.state = WindowState::Normal;
    r.place.rect = Some(Rect::new(0, 0, 100, 100));
    assert!(validate(&r, &set_with(r.clone())).is_empty());
}

#[test]
fn a_blank_name_is_rejected() {
    let r = rule("  ");
    assert!(
        validate(&r, &set_with(r.clone()))
            .iter()
            .any(|e| e.contains("nombre"))
    );
}

#[test]
fn no_monitor_at_all_is_rejected() {
    let mut r = rule("n");
    r.place.monitor_aliases.clear();
    assert!(
        validate(&r, &set_with(r.clone()))
            .iter()
            .any(|e| e.contains("monitor"))
    );
}
