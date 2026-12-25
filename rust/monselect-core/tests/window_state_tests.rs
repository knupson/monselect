use crate::support::*;

#[test]
fn defines_the_four_states_from_the_spec() {
    fn ordinal(state: WindowState) -> usize {
        match state {
            WindowState::Normal => 0,
            WindowState::Maximized => 1,
            WindowState::Minimized => 2,
            WindowState::Borderless => 3,
        }
    }
    let states = [
        WindowState::Normal,
        WindowState::Maximized,
        WindowState::Minimized,
        WindowState::Borderless,
    ];
    assert_eq!(
        ["Normal", "Maximized", "Minimized", "Borderless"],
        states.map(|s| format!("{s:?}"))
    );
    for state in states {
        assert_eq!(ordinal(state), state as usize);
    }
}
