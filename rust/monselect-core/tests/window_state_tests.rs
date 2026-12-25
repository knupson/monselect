use crate::support::*;

#[test]
fn defines_the_four_states_from_the_spec() {
    assert_eq!(
        ["Normal", "Maximized", "Minimized", "Borderless"],
        WindowState::NAMES
    );
}
