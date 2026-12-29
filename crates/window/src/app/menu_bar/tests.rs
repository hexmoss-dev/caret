use caret_protocol::layout::{Node, WHOLE};
use caret_protocol::{
    Message, Mode, Point, Question, Request, Selection, SessionId, Tab as WireTab, TerminalId,
};

use super::super::tests::{Harness, wire_frame};
use crate::config::Config;
use crate::shortcuts::{Action, Shortcut};
use crate::tr;

fn find_item(
    h: &Harness,
    menu_label: &str,
    item_label: &str,
) -> (u32, bool, bool, String, Option<String>) {
    let snapshot = h.driver.app_menu_snapshot().expect("global menu snapshot");
    let menu = snapshot
        .menus
        .iter()
        .find(|menu| menu.label == menu_label)
        .unwrap_or_else(|| panic!("menu {menu_label:?} missing"));
    let item = menu
        .items
        .iter()
        .find(|item| item.label == item_label)
        .unwrap_or_else(|| panic!("item {item_label:?} missing in {menu_label:?}"));
    (
        item.id,
        item.enabled,
        item.destructive,
        format!("{:?}", item.toggle),
        item.accelerator.clone(),
    )
}

#[test]
fn snapshot_publishes_app_menu_five_top_menus_and_live_shortcuts() {
    let mut h = Harness::with_about(Config::default());
    h.attach_single_tab(SessionId(1), TerminalId(1), "zsh");

    let snapshot = h.driver.app_menu_snapshot().expect("global menu snapshot");
    let headers: Vec<(&str, Option<char>)> = snapshot
        .menus
        .iter()
        .map(|menu| (menu.label.as_str(), menu.mnemonic))
        .collect();
    let expected = [
        (tr!("terminal"), None),
        (tr!("file"), Some('f')),
        (tr!("edit"), Some('e')),
        (tr!("view"), Some('v')),
        (tr!("panes"), Some('p')),
        (tr!("window"), Some('w')),
    ];
    let expected_refs: Vec<(&str, Option<char>)> = expected
        .iter()
        .map(|(label, mnemonic)| (label.as_str(), *mnemonic))
        .collect();
    assert_eq!(headers, expected_refs);

    let (_, prefs_enabled, _, _, prefs_accel) =
        find_item(&h, &tr!("terminal"), &tr!("preferences"));
    assert!(prefs_enabled);
    assert_eq!(prefs_accel.as_deref(), Some("Ctrl+,"));

    let mut updated = Config::default();
    updated.keys.insert(
        Action::NewTab,
        vec![Shortcut::parse("Ctrl+Alt+F9").expect("valid shortcut")],
    );
    h.with_app_mut(|app| app.reconfigure(updated));
    assert_eq!(
        find_item(&h, &tr!("file"), &tr!("new-tab")).4.as_deref(),
        Some("Ctrl+Alt+F9")
    );
}

#[test]
fn selection_protection_and_split_drive_menu_enablement() {
    let mut h = Harness::with_about(Config::default());
    h.attach_single_tab(SessionId(1), TerminalId(1), "zsh");

    assert!(!find_item(&h, &tr!("edit"), &tr!("copy")).1);
    assert!(!find_item(&h, &tr!("edit"), &tr!("deselect")).1);
    assert!(find_item(&h, &tr!("file"), &tr!("close-tab")).1);
    assert!(!find_item(&h, &tr!("panes"), &tr!("close-pane")).1);
    assert!(!find_item(&h, &tr!("panes"), &tr!("focus-pane-left")).1);

    let mut frame = wire_frame(&["hello"], Some((0, 0)), 0, 0, Mode::empty());
    frame.selection = Some(Selection {
        start: Point { line: 0, column: 0 },
        end: Point { line: 0, column: 4 },
        block: false,
    });
    h.deliver(Message::Frame {
        terminal: TerminalId(1),
        frame,
    });
    assert!(find_item(&h, &tr!("edit"), &tr!("copy")).1);
    assert!(find_item(&h, &tr!("edit"), &tr!("deselect")).1);

    h.deliver(Message::Layout {
        session: SessionId(1),
        tab: TerminalId(1),
        root: Node::Split {
            vertical: true,
            share: WHOLE / 2,
            first: Box::new(Node::Pane {
                terminal: TerminalId(1),
            }),
            second: Box::new(Node::Pane {
                terminal: TerminalId(2),
            }),
        },
    });
    assert!(find_item(&h, &tr!("panes"), &tr!("close-pane")).1);
    assert!(find_item(&h, &tr!("panes"), &tr!("focus-pane-left")).1);

    h.deliver(Message::TabProtected {
        terminal: TerminalId(1),
        protected: true,
    });
    assert_eq!(
        find_item(&h, &tr!("file"), &tr!("protect-tab")).3,
        "Checkbox(true)"
    );
    assert!(!find_item(&h, &tr!("file"), &tr!("close-tab")).1);
    assert!(!find_item(&h, &tr!("panes"), &tr!("close-pane")).1);
}

#[test]
fn activating_view_panes_and_app_menu_items_dispatches_actions() {
    let mut h = Harness::with_about(Config::default());
    h.attach_single_tab(SessionId(1), TerminalId(1), "zsh");
    h.driver.set_global_menu_active(true);

    assert!(!find_item(&h, &tr!("view"), &tr!("original-size")).1);
    let zoom_in_id = find_item(&h, &tr!("view"), &tr!("zoom-in")).0;
    assert!(h.driver.activate_global_menu_item(zoom_in_id));
    assert_eq!(h.with_app(|app| app.zoom), 1);
    assert!(find_item(&h, &tr!("view"), &tr!("original-size")).1);

    let reset_id = find_item(&h, &tr!("view"), &tr!("original-size")).0;
    assert!(h.driver.activate_global_menu_item(reset_id));
    assert_eq!(h.with_app(|app| app.zoom), 0);
    assert!(!find_item(&h, &tr!("view"), &tr!("original-size")).1);

    let control_id = find_item(&h, &tr!("panes"), &tr!("move-and-resize-panes")).0;
    assert!(h.driver.activate_global_menu_item(control_id));
    assert!(h.with_app(|app| app.control));
    assert_eq!(
        find_item(&h, &tr!("panes"), &tr!("move-and-resize-panes")).3,
        "Checkbox(true)"
    );
    assert!(h.driver.activate_global_menu_item(control_id));
    assert!(!h.with_app(|app| app.control));

    let find_id = find_item(&h, &tr!("edit"), &tr!("find")).0;
    assert!(h.driver.activate_global_menu_item(find_id));
    assert!(h.with_app(|app| app.chrome.search.is_some()));

    let prefs_id = find_item(&h, &tr!("terminal"), &tr!("preferences")).0;
    assert!(h.driver.activate_global_menu_item(prefs_id));
    assert!(h.with_app(|app| app.chrome.preferences.is_some()));
}

#[test]
fn window_menu_reflects_tabs_sessions_and_dispatches_navigation() {
    let mut h = Harness::with_about(Config::default());
    h.attach_single_tab(SessionId(1), TerminalId(1), "one");
    h.driver.set_global_menu_active(true);

    assert!(!find_item(&h, &tr!("window"), &tr!("next-tab")).1);
    assert!(!find_item(&h, &tr!("window"), &tr!("next-session")).1);
    assert!(!find_item(&h, &tr!("window"), &tr!("detach-session")).1);

    h.deliver(Message::TabOpened {
        session: SessionId(1),
        index: 1,
        tab: WireTab {
            terminal: TerminalId(2),
            title: "two".to_owned(),
            name: None,
        },
    });
    assert!(find_item(&h, &tr!("window"), &tr!("next-tab")).1);

    let next_tab_id = find_item(&h, &tr!("window"), &tr!("next-tab")).0;
    assert!(h.driver.activate_global_menu_item(next_tab_id));
    assert_eq!(h.with_app(|app| app.selected), 1);

    let sessions_id = find_item(&h, &tr!("window"), &tr!("sessions")).0;
    assert!(h.driver.activate_global_menu_item(sessions_id));
    assert!(h.drain_requests().iter().any(|req| matches!(
        req,
        Request::Ask {
            question: Question::SessionList,
            ..
        }
    )));
}

#[test]
fn fallback_window_menu_folds_top_menus_and_keeps_terminal_alt_keys_unintercepted() {
    let mut h = Harness::with_about(Config::default());
    h.attach_single_tab(SessionId(1), TerminalId(1), "zsh");

    let before = h.driver.texts();
    h.driver.press("Window Menu");
    let after = h.driver.texts();
    for expected in [
        tr!("new-window"),
        tr!("detach-window"),
        tr!("file"),
        tr!("edit"),
        tr!("view"),
        tr!("panes"),
        tr!("window"),
        tr!("preferences"),
        tr!("quit"),
    ] {
        let added = after.iter().filter(|t| *t == &expected).count()
            - before.iter().filter(|t| *t == &expected).count();
        assert_eq!(
            added, 1,
            "expected one {expected:?} entry in fallback window menu"
        );
    }
    h.driver.shortcut("Escape");

    h.driver.set_global_menu_active(true);
    h.driver.shortcut("<Alt>f");
    assert_eq!(h.driver.take_global_menu_open(), None);

    h.driver.press("Window Menu");
    assert!(h.driver.shows(&tr!("new-window")));
    assert!(!h.driver.shows(&tr!("file")));
    assert!(!h.driver.shows(&tr!("panes")));
    assert!(!h.driver.shows(&tr!("preferences")));
}
