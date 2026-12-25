use super::*;

#[test]
fn the_state_reads_back_as_it_was_written() {
    let state = WindowState {
        size: Some((900, 640)),
        maximized: true,
    };
    assert_eq!(WindowState::parse(&state.document().to_string()), state);
    assert_eq!(
        WindowState::parse("size = [0, 10]\n"),
        WindowState::default()
    );
    assert_eq!(WindowState::parse("not toml ["), WindowState::default());
}
