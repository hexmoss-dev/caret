use toml_edit::DocumentMut;

use super::*;

fn read(text: &str) -> Result<Preset, PresetError> {
    let document = text.parse::<DocumentMut>().unwrap();
    Preset::read("dev", document.as_table())
}

#[test]
fn a_layout_past_what_a_tab_or_the_stack_takes_is_refused() {
    let nested = format!("{}a{}", "(".repeat(200_000), ")".repeat(200_000));
    assert_eq!(parse_layout(&nested), Err(PresetError::TooDeep));
    let names: Vec<String> = (0..=MOST_PANES).map(|at| format!("p{at}")).collect();
    assert_eq!(
        parse_layout(&names.join(" | ")),
        Err(PresetError::TooManyPanes)
    );
    let names = &names[..MOST_PANES];
    assert!(parse_layout(&names.join(" | ")).is_ok());
}

fn names(preset: &Preset) -> Vec<&str> {
    preset
        .shape
        .panes()
        .iter()
        .map(|pane| pane.name.as_str())
        .collect()
}

#[test]
fn a_layout_line_makes_splits_with_their_sizes() {
    let preset = read("layout = \"editor 60% | (logs / shell)\"").unwrap();
    assert_eq!(names(&preset), ["editor", "logs", "shell"]);
    let Shape::Split {
        vertical,
        share,
        second,
        ..
    } = &preset.shape
    else {
        panic!("{preset:?}");
    };
    assert!(*vertical);
    assert_eq!(*share, 6000);
    assert!(matches!(
        **second,
        Shape::Split {
            vertical: false,
            share: 5000,
            ..
        }
    ));
}

#[test]
fn panes_without_a_size_share_what_the_others_leave() {
    let preset = read("layout = \"a | b | c\"").unwrap();
    let Shape::Split { share, second, .. } = &preset.shape else {
        panic!("{preset:?}");
    };
    assert_eq!(*share, 3333);
    assert!(matches!(**second, Shape::Split { share: 5000, .. }));

    let preset = read("layout = \"a 20% / b / c 20%\"").unwrap();
    let picture = preset.picture();
    assert!((picture[0][3] - 0.2).abs() < 0.001);
    assert!((picture[1][3] - 0.6).abs() < 0.001);
    assert!((picture[2][1] - 0.8).abs() < 0.001);
}

#[test]
fn a_layout_that_cannot_be_made_says_why() {
    for (layout, expected, why) in [
        ("a", PresetError::SinglePane, "only one pane"),
        ("a | b / c", PresetError::MixedDirections, "parentheses"),
        ("(a | b", PresetError::UnmatchedOpen, "without its `)`"),
        ("a | b)", PresetError::UnmatchedClose, "without its `(`"),
        ("a | ", PresetError::MissingPane, "missing a pane"),
        (
            "a 100% | b",
            PresetError::InvalidPercent("100%".to_owned()),
            "not from 1% to 99%",
        ),
        ("a 70% | b 40%", PresetError::InvalidRowTotal(110), "110%"),
        ("a 60% | b 30%", PresetError::InvalidRowTotal(90), "90%"),
        ("(a | b) 50%", PresetError::SizedSinglePart, "all the room"),
    ] {
        let error = read(&format!("layout = \"{layout}\"")).unwrap_err();
        assert_eq!(error, expected, "{layout}");
        assert!(error.to_string().contains(why), "{layout}: {error}");
    }
}

#[test]
fn panes_take_their_settings_and_one_is_kept() {
    let preset = read(
        "layout = \"editor | logs\"\nshortcut = \"Ctrl+Alt+P\"\n\
         [panes.editor]\ncommand = \"nvim 'a b'\"\n\
         [panes.logs]\ndirectory = \"~/src\"\n",
    )
    .unwrap();
    let panes = preset.shape.panes();
    assert_eq!(panes[0].command, ["nvim", "a b"]);
    assert_eq!(panes[1].directory.as_deref(), Some("~/src"));
    assert_eq!(preset.kept().name, "logs");
    assert!(preset.shortcut.is_some());

    let marked = read("layout = \"a | b\"\n[panes.b]\nkeep = true\n").unwrap();
    assert_eq!(marked.kept().name, "b");
    let first = read("layout = \"a | b\"").unwrap();
    assert_eq!(first.kept().name, "a");
}

#[test]
fn settings_that_contradict_each_other_say_why() {
    for (text, expected, why) in [
        (
            "[panes.a]\nkeep = true\n[panes.b]\nkeep = true\n",
            PresetError::MultipleKeep,
            "more than one",
        ),
        (
            "[panes.a]\nkeep = true\ncommand = \"top\"\n",
            PresetError::KeepWithCommand("a".to_owned()),
            "already running",
        ),
        (
            "[panes.c]\nkeep = true\n",
            PresetError::UnknownPane("c".to_owned()),
            "no pane `c`",
        ),
        (
            "[panes.a]\nkep = true\n",
            PresetError::UnknownPaneSetting {
                pane: "a".to_owned(),
                key: "kep".to_owned(),
            },
            "no setting `kep`",
        ),
        (
            "[panes.a]\ncommand = \"'open\"\n",
            PresetError::CommandOpenQuote("a".to_owned()),
            "open quote",
        ),
    ] {
        let error = read(&format!("layout = \"a | b\"\n{text}")).unwrap_err();
        assert_eq!(error, expected, "{text}");
        assert!(error.to_string().contains(why), "{text}: {error}");
    }
    assert_eq!(read(""), Err(PresetError::MissingLayout));
    assert_eq!(
        read("layout = \"a | b\"\nsize = 3\n"),
        Err(PresetError::UnknownSetting("size".to_owned()))
    );
}

#[test]
fn a_name_used_twice_gives_both_panes_its_settings() {
    let preset = read("layout = \"a | b | a\"\n[panes.a]\ncommand = \"top\"\n").unwrap();
    let panes = preset.shape.panes();
    assert_eq!(panes[0].command, ["top"]);
    assert_eq!(panes[2].command, ["top"]);
    assert!(panes[1].keep);
    assert!(!preset.opens_tab);
    let error = read("layout = \"a | a\"\n[panes.a]\nkeep = true\n").unwrap_err();
    assert_eq!(error, PresetError::MultipleKeep);
    assert!(error.to_string().contains("more than one"), "{error}");
}

#[test]
fn a_layout_with_a_command_in_every_pane_opens_a_tab_starting_with_the_first() {
    let preset = read("layout = \"a | a\"\n[panes.a]\ncommand = \"top\"\n").unwrap();
    assert!(preset.opens_tab);
    assert_eq!(preset.kept().command, ["top"]);
    assert_eq!(
        preset.shape.panes().iter().filter(|pane| pane.keep).count(),
        1
    );
    assert!(!read("layout = \"a | b\"").unwrap().opens_tab);
}

#[test]
fn a_focused_pane_running_a_program_saves_it_and_keeps_nothing() {
    let (a, b) = (TerminalId(7), TerminalId(8));
    let root = Node::Split {
        vertical: true,
        share: 5000,
        first: Box::new(Node::Pane { terminal: a }),
        second: Box::new(Node::Pane { terminal: b }),
    };
    let programs = HashMap::from([(a, "nvim".to_owned()), (b, "top".to_owned())]);
    let (_, panes) = saved(&root, a, &programs, &HashMap::new());
    assert_eq!(panes[0].command.as_deref(), Some("nvim"));
    assert_eq!(panes[1].command.as_deref(), Some("top"));
    assert!(panes.iter().all(|pane| !pane.keep));
}

#[test]
fn a_layout_saved_reads_back_the_same() {
    let (a, b, c) = (TerminalId(7), TerminalId(8), TerminalId(9));
    let root = Node::Split {
        vertical: true,
        share: 7000,
        first: Box::new(Node::Pane { terminal: a }),
        second: Box::new(Node::Split {
            vertical: false,
            share: 2500,
            first: Box::new(Node::Pane { terminal: b }),
            second: Box::new(Node::Pane { terminal: c }),
        }),
    };
    let programs = HashMap::from([(a, "nvim".to_owned()), (c, "top".to_owned())]);
    let directories = HashMap::from([(b, "/tmp".to_owned())]);
    let (layout, panes) = saved(&root, b, &programs, &directories);
    assert_eq!(layout, "pane1 70% | (pane2 25% / pane3 75%) 30%");
    assert!(panes[1].keep);
    assert_eq!(panes[0].command.as_deref(), Some("nvim"));
    assert_eq!(panes[1].command, None);
    assert_eq!(panes[1].directory.as_deref(), Some("/tmp"));
    assert_eq!(panes[2].command.as_deref(), Some("top"));

    let preset = read(&format!("layout = \"{layout}\"")).unwrap();
    let tree = preset.shape.tree();
    let shares = |node: &Node| match node {
        Node::Split { share, .. } => *share,
        Node::Pane { .. } => 0,
    };
    assert_eq!(shares(&tree), 7000);
    let Node::Split { second, .. } = &tree else {
        panic!("{tree:?}");
    };
    assert_eq!(shares(second), 2500);
    assert_eq!(tree.panes().len(), 3);
}

#[test]
fn multi_pane_rows_preserve_order_and_shares() {
    let preset = read("layout = \"a 10% | b 20% | c 30% | d 40%\"").expect("valid preset");
    assert_eq!(names(&preset), ["a", "b", "c", "d"]);
    let picture = preset.picture();
    assert!((picture[0][2] - 0.1).abs() < 0.001);
    assert!((picture[1][2] - 0.2).abs() < 0.001);
    assert!((picture[2][2] - 0.3).abs() < 0.001);
    assert!((picture[3][2] - 0.4).abs() < 0.001);

    let single_paren = read("layout = \"(a)\"").expect_err("single pane must fail");
    assert_eq!(single_paren, PresetError::SinglePane);
    assert!(
        single_paren.to_string().contains("only one pane"),
        "{single_paren}"
    );
    let sized_single = read("layout = \"a 50%\"").expect_err("sized single pane must fail");
    assert_eq!(sized_single, PresetError::SizedSinglePart);
    assert!(
        sized_single.to_string().contains("all the room"),
        "{sized_single}"
    );
}
