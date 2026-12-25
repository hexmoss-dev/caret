use caret_protocol::Tab;

use super::*;

fn entry(session: u32, name: Option<&str>, clients: u32, tabs: usize) -> SessionEntry {
    SessionEntry {
        session: SessionId(session),
        name: name.map(str::to_owned),
        color: None,
        tabs: (0..tabs)
            .map(|tab| Tab {
                terminal: TerminalId(session * 10 + tab as u32),
                title: "zsh".to_owned(),
                name: None,
            })
            .collect(),
        panes: tabs as u32,
        clients,
    }
}

#[test]
fn a_session_is_found_by_its_number_before_its_name() {
    let sessions = [entry(1, Some("2"), 0, 1), entry(2, Some("build"), 0, 1)];
    assert_eq!(find(&sessions, "2").expect("number match"), SessionId(2));
    assert_eq!(find(&sessions, "build").expect("name match"), SessionId(2));
    let missing = find(&sessions, "nothing").expect_err("unknown session");
    assert!(matches!(missing, SessionError::NotFound(ref name) if name == "nothing"));
    assert_eq!(missing.to_string(), "no session is called nothing");
}

#[test]
fn attach_without_a_name_takes_only_a_lone_detached_session() {
    let one = [entry(1, None, 1, 1), entry(2, None, 0, 1)];
    assert_eq!(
        only_detached(&one).expect("lone detached session"),
        SessionId(2)
    );
    let two = [entry(1, None, 0, 1), entry(2, None, 0, 1)];
    assert!(matches!(
        only_detached(&two),
        Err(Failure::Usage(UsageError::MultipleDetached))
    ));
    let none = [entry(1, None, 1, 1), entry(2, None, 0, 0)];
    assert!(matches!(
        only_detached(&none),
        Err(Failure::Failed(SessionError::NoneDetached))
    ));
}

#[test]
fn the_listing_says_what_a_session_holds() {
    let listed = listing(
        &[entry(3, Some("build"), 1, 2), entry(4, None, 0, 1)],
        &BTreeSet::new(),
    );
    assert_eq!(
        listed,
        "   3  build         2 tabs, 2 panes  shown  zsh\n   \
         4  -             1 tab, 1 pane  detached  zsh\n"
    );
    let protected = BTreeSet::from([(SessionId(4), TerminalId(40))]);
    let listed = listing(&[entry(4, None, 0, 1)], &protected);
    assert_eq!(
        listed,
        "   4  -             1 tab, 1 pane  detached, protected  zsh\n"
    );
}
