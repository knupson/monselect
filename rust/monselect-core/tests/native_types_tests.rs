use crate::support::*;

#[test]
fn rect_computes_width_and_height() {
    let r = Rect::new(3000, 0, 4920, 1080);
    assert_eq!(1920, r.width());
    assert_eq!(1080, r.height());
    assert!(!r.is_empty());
}

#[test]
fn rect_with_zero_area_is_empty() {
    assert!(Rect::new(10, 10, 10, 400).is_empty());
    assert!(Rect::new(10, 10, 400, 10).is_empty());
}

#[test]
fn recognises_the_measured_borderless_style() {
    assert!(is_borderless(0x150B0000));
}

#[test]
fn a_normal_overlapped_window_is_not_borderless() {
    let overlapped = style::VISIBLE | style::CAPTION | style::THICK_FRAME;
    assert!(!is_borderless(overlapped));
}

#[test]
fn stripping_borders_produces_a_borderless_style_and_keeps_the_rest() {
    let overlapped = style::VISIBLE | style::CAPTION | style::THICK_FRAME;

    let stripped = strip_borders(overlapped);

    assert!(is_borderless(stripped));
    assert_eq!(style::VISIBLE, stripped & style::VISIBLE);
}

#[test]
fn stripping_borders_twice_changes_nothing_further() {
    let once = strip_borders(0x00CF0000);
    assert_eq!(once, strip_borders(once));
}

#[test]
fn an_invisible_window_is_never_an_application_window() {
    assert!(!is_application_window(false, false, 0, 0));
}

#[test]
fn a_visible_owned_window_is_not_an_application_window() {
    assert!(!is_application_window(true, true, 0, 0));
}

#[test]
fn a_visible_toolwindow_is_not_an_application_window() {
    assert!(!is_application_window(
        true,
        false,
        0,
        ex_style::TOOL_WINDOW
    ));
}

#[test]
fn ws_ex_appwindow_wins_over_owner_and_toolwindow() {
    assert!(is_application_window(
        true,
        true,
        0,
        ex_style::APP_WINDOW | ex_style::TOOL_WINDOW
    ));
}

#[test]
fn but_ws_ex_appwindow_cannot_resurrect_a_window_that_is_not_visible() {
    assert!(!is_application_window(
        false,
        false,
        0,
        ex_style::APP_WINDOW
    ));
}

#[test]
fn a_plain_visible_top_level_window_is_an_application_window() {
    assert!(is_application_window(true, false, 0, 0));
}

#[test]
fn a_child_window_is_never_an_application_window() {
    assert!(!is_application_window(true, false, style::CHILD, 0));
}

#[test]
fn not_even_ws_ex_appwindow_rescues_a_child_window() {
    assert!(!is_application_window(
        true,
        false,
        style::CHILD,
        ex_style::APP_WINDOW
    ));
}

#[test]
fn a_popup_without_a_title_bar_is_not_an_application_window() {
    assert!(!is_application_window(true, false, 0x960B0000, 0));
}

#[test]
fn a_popup_that_does_have_a_title_bar_is_an_application_window() {
    assert!(is_application_window(true, false, 0x95CF0000, 0));
}

#[test]
fn a_window_without_a_title_bar_that_is_not_a_popup_stays_an_application_window() {
    assert!(is_application_window(true, false, 0x15000000, 0));
}

#[test]
fn ws_ex_appwindow_wins_over_a_popup_without_a_title_bar() {
    assert!(is_application_window(
        true,
        false,
        0x960B0000,
        ex_style::APP_WINDOW
    ));
}
