use super::*;

#[test]
fn text_error_displays_terminal_and_connection_messages() {
    assert_eq!(
        TextError::Closed.to_string(),
        "the server closed the connection"
    );
    let read = TextError::ReadTerminal(rustix::io::Errno::NOTTY);
    assert!(read.to_string().starts_with("reading the terminal: "));
    let configure = TextError::ConfigureTerminal(rustix::io::Errno::NOTTY);
    assert!(
        configure
            .to_string()
            .starts_with("setting the terminal up: ")
    );
}
