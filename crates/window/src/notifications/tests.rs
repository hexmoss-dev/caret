use super::*;

fn notice(terminal: u32, body: &str) -> Notice {
    Notice {
        terminal: TerminalId(terminal),
        title: String::new(),
        body: body.to_owned(),
    }
}

#[test]
fn only_the_last_notification_waiting_for_a_tab_is_sent() {
    let (sender, waiting) = mpsc::channel();
    for body in ["a", "b", "c"] {
        sender.send(notice(1, body)).unwrap();
    }
    sender.send(notice(2, "d")).unwrap();
    sender.send(notice(1, "e")).unwrap();
    let sent = newest(notice(1, "first"), &waiting);
    let sent: Vec<(u32, &str)> = sent
        .iter()
        .map(|notice| (notice.terminal.0, notice.body.as_str()))
        .collect();
    assert_eq!(sent, [(2, "d"), (1, "e")]);
}
