use caret_protocol::{SessionId, Tab, TerminalId};

use super::*;

#[test]
fn text_is_escaped_as_json_wants() {
    assert_eq!(quoted("a\"b\\c"), r#""a\"b\\c""#);
    assert_eq!(quoted("a\nb\tc\r"), r#""a\nb\tc\r""#);
    assert_eq!(quoted("\u{1b}[0m"), r#""\u001b[0m""#);
    assert_eq!(quoted("日本語 é"), "\"日本語 é\"");
}

#[test]
fn answers_have_the_shape_scripts_read() {
    assert_eq!(ok(&[]), r#"{"ok":true}"#);
    assert_eq!(
        ok(&["\"session\":3".to_owned()]),
        r#"{"ok":true,"session":3}"#
    );
    assert_eq!(error("no \"x\""), r#"{"ok":false,"error":"no \"x\""}"#);
    let entry = SessionEntry {
        session: SessionId(2),
        name: Some("build".to_owned()),
        color: None,
        tabs: vec![Tab {
            terminal: TerminalId(7),
            title: "make".to_owned(),
            name: None,
        }],
        panes: 1,
        clients: 0,
    };
    assert_eq!(
        sessions(&[entry], &BTreeSet::from([(SessionId(2), TerminalId(7))])),
        r#""sessions":[{"session":2,"name":"build","color":null,"panes":1,"clients":0,"protected":true,"tabs":[{"terminal":7,"title":"make","name":null,"protected":true}]}]"#
    );
}
