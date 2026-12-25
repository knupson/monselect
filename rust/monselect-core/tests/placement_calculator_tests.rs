use crate::support::*;

#[test]
fn maximized_targets_the_work_area_so_the_taskbar_stays_visible() {
    let result = compute(
        &right(),
        WindowState::Maximized,
        None,
        CURRENT,
        RectSpace::Desktop,
    );

    assert_eq!(ShowCommand::Maximized, result.show_cmd);
    assert_eq!(right().work_area, result.expected_bounds);
    assert!(!result.strip_borders);
}

#[test]
fn maximized_puts_the_restore_rect_inside_the_target_monitor() {
    let target = right();

    let result = compute(
        &target,
        WindowState::Maximized,
        None,
        CURRENT,
        RectSpace::Desktop,
    );

    assert!(result.normal_position.left >= target.work_area.left);
    assert!(result.normal_position.top >= target.work_area.top);
    assert!(result.normal_position.right <= target.work_area.right);
    assert!(result.normal_position.bottom <= target.work_area.bottom);
}

#[test]
fn maximized_preserves_the_current_window_size_in_the_restore_rect() {
    let result = compute(
        &right(),
        WindowState::Maximized,
        None,
        CURRENT,
        RectSpace::Desktop,
    );

    assert_eq!(CURRENT.width(), result.normal_position.width());
    assert_eq!(CURRENT.height(), result.normal_position.height());
}

#[test]
fn borderless_targets_the_full_monitor_and_strips_the_frame() {
    let result = compute(
        &right(),
        WindowState::Borderless,
        None,
        CURRENT,
        RectSpace::Desktop,
    );

    assert_eq!(ShowCommand::Maximized, result.show_cmd);
    assert_eq!(right().bounds, result.expected_bounds);
    assert!(result.strip_borders);
}

#[test]
fn borderless_reproduces_the_rect_measured_on_rust_desk() {
    let result = compute(
        &right(),
        WindowState::Borderless,
        None,
        CURRENT,
        RectSpace::Desktop,
    );

    assert_eq!(Rect::new(3000, 0, 4920, 1080), result.expected_bounds);
}

#[test]
fn minimized_still_moves_the_restore_rect_to_the_target_monitor() {
    let result = compute(
        &vertical(),
        WindowState::Minimized,
        None,
        CURRENT,
        RectSpace::Desktop,
    );

    assert_eq!(ShowCommand::Minimized, result.show_cmd);
    assert!(result.normal_position.left >= vertical().work_area.left);
    assert!(result.normal_position.top >= vertical().work_area.top);
}

#[test]
fn normal_without_an_explicit_rect_centres_the_current_size_on_the_monitor() {
    let target = right();

    let result = compute(
        &target,
        WindowState::Normal,
        None,
        CURRENT,
        RectSpace::Desktop,
    );

    assert_eq!(ShowCommand::Normal, result.show_cmd);
    assert_eq!(CURRENT.width(), result.normal_position.width());
    assert_eq!(CURRENT.height(), result.normal_position.height());

    let expected_left = target.work_area.left + (target.work_area.width() - CURRENT.width()) / 2;
    assert_eq!(expected_left, result.normal_position.left);
}

#[test]
fn normal_with_an_explicit_rect_uses_it_verbatim() {
    let wanted = Rect::new(3100, 50, 4000, 800);

    let result = compute(
        &right(),
        WindowState::Normal,
        Some(wanted),
        CURRENT,
        RectSpace::Desktop,
    );

    assert_eq!(wanted, result.normal_position);
    assert_eq!(wanted, result.expected_bounds);
}

#[test]
fn works_on_a_monitor_whose_origin_is_negative() {
    let target = above();

    let result = compute(
        &target,
        WindowState::Maximized,
        None,
        CURRENT,
        RectSpace::Desktop,
    );

    assert_eq!(target.work_area, result.expected_bounds);
    assert!(result.normal_position.top < 0);
    assert!(result.normal_position.bottom <= target.work_area.bottom);
}

#[test]
fn a_window_larger_than_the_target_monitor_is_clamped_to_the_work_area() {
    let huge = Rect::new(0, 0, 4000, 3000);
    let target = right();

    let result = compute(&target, WindowState::Normal, None, huge, RectSpace::Desktop);

    assert!(result.normal_position.width() <= target.work_area.width());
    assert!(result.normal_position.height() <= target.work_area.height());
    assert!(result.normal_position.left >= target.work_area.left);
    assert!(result.normal_position.top >= target.work_area.top);
}

#[test]
fn an_explicit_rect_is_ignored_for_states_other_than_normal() {
    let wanted = Rect::new(3100, 50, 4000, 800);

    let result = compute(
        &right(),
        WindowState::Maximized,
        Some(wanted),
        CURRENT,
        RectSpace::Desktop,
    );

    assert_eq!(right().work_area, result.expected_bounds);
}

#[test]
fn a_monitor_relative_rect_is_translated_by_the_monitor_origin() {
    let target = vertical();
    let wanted = Rect::new(0, 0, 1080, 944);

    let result = compute(
        &target,
        WindowState::Normal,
        Some(wanted),
        CURRENT,
        RectSpace::Monitor,
    );

    assert_eq!(Rect::new(1920, -842, 3000, 102), result.expected_bounds);
    assert_eq!(Rect::new(1920, -842, 3000, 102), result.normal_position);
}

#[test]
fn a_monitor_relative_rect_follows_the_panel_when_it_moves() {
    let moved = MonitorInfo {
        bounds: Rect::new(1920, -846, 3000, 1074),
        work_area: Rect::new(1920, -846, 3000, 1042),
        ..vertical()
    };
    let wanted = Rect::new(0, 0, 1080, 944);

    let result = compute(
        &moved,
        WindowState::Normal,
        Some(wanted),
        CURRENT,
        RectSpace::Monitor,
    );

    assert_eq!(Rect::new(1920, -846, 3000, 98), result.expected_bounds);
}

#[test]
fn a_desktop_rect_is_still_used_verbatim() {
    let wanted = Rect::new(3100, 50, 4000, 800);

    let result = compute(
        &right(),
        WindowState::Normal,
        Some(wanted),
        CURRENT,
        RectSpace::Desktop,
    );

    assert_eq!(wanted, result.expected_bounds);
}

#[test]
fn the_computation_is_deterministic() {
    let a = compute(
        &right(),
        WindowState::Maximized,
        None,
        CURRENT,
        RectSpace::Desktop,
    );
    let b = compute(
        &right(),
        WindowState::Maximized,
        None,
        CURRENT,
        RectSpace::Desktop,
    );

    assert_eq!(a, b);
}
