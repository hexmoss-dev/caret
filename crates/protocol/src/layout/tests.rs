use super::*;

fn pane(id: u32) -> Node {
    Node::Pane {
        terminal: TerminalId(id),
    }
}

#[test]
fn panes_split_close_and_divide_in_order() {
    let mut root = pane(1);
    assert!(root.split(TerminalId(1), TerminalId(2), true));
    assert!(root.split(TerminalId(1), TerminalId(3), false));
    assert!(!root.split(TerminalId(9), TerminalId(4), false));
    assert_eq!(root.panes(), [TerminalId(1), TerminalId(3), TerminalId(2)]);

    assert!(root.divide(TerminalId(2), 7000));
    assert!(root.divide(TerminalId(3), 0));
    assert!(!root.divide(TerminalId(1), 5000));
    let Node::Split { share, first, .. } = &root else {
        panic!("{root:?}");
    };
    assert_eq!(*share, 7000);
    assert_eq!(root.share(TerminalId(2)), Some(7000));
    assert!(matches!(**first, Node::Split { share: 1, .. }));

    let root = root.without(TerminalId(1)).unwrap();
    assert_eq!(root.panes(), [TerminalId(3), TerminalId(2)]);
    assert_eq!(root.first(), TerminalId(3));
    let root = root.without(TerminalId(2)).unwrap();
    assert_eq!(root, pane(3));
    assert_eq!(root.without(TerminalId(3)), None);
}

#[test]
fn panes_swap_and_go_beside_others() {
    let mut root = pane(1);
    root.split(TerminalId(1), TerminalId(2), true);
    assert!(root.swap(TerminalId(1), TerminalId(2)));
    assert_eq!(root.panes(), [TerminalId(2), TerminalId(1)]);
    assert!(!root.swap(TerminalId(1), TerminalId(9)));

    assert!(root.beside(TerminalId(1), TerminalId(3), Side::Above));
    let Node::Split { second, .. } = &root else {
        panic!("{root:?}");
    };
    assert!(matches!(
        **second,
        Node::Split {
            vertical: false,
            ..
        }
    ));
    assert_eq!(root.panes(), [TerminalId(2), TerminalId(3), TerminalId(1)]);
    assert!(root.beside(TerminalId(2), TerminalId(4), Side::Right));
    assert_eq!(
        root.panes(),
        [TerminalId(2), TerminalId(4), TerminalId(3), TerminalId(1)]
    );
    assert!(!root.beside(TerminalId(9), TerminalId(5), Side::Left));
}

fn nested(depth: usize) -> Vec<u8> {
    // Each level: the tag of a split, which way, its share, and then its first side.
    let mut bytes = [2, 1, 1].repeat(depth);
    bytes.push(0);
    // Each second side, as the levels close: a pane that is kept.
    bytes.extend(std::iter::repeat_n(0, depth));
    bytes
}

#[test]
fn a_plan_nested_past_what_a_stack_takes_is_refused() {
    let plan = crate::wire::decode::<Plan>(&nested(crate::wire::DEEPEST)).unwrap();
    assert_eq!(plan.panes(), crate::wire::DEEPEST + 1);
    assert_eq!(
        crate::wire::decode::<Plan>(&nested(crate::wire::DEEPEST + 1)),
        Err(crate::wire::DecodeError::TooDeep)
    );
    // Far past any stack, in a thread with no more of it than a client's.
    assert_eq!(
        crate::wire::decode::<Plan>(&nested(10_000_000)),
        Err(crate::wire::DecodeError::TooDeep)
    );
}

#[test]
fn a_tree_goes_through_the_wire_whole() {
    let mut root = pane(1);
    root.split(TerminalId(1), TerminalId(2), true);
    root.split(TerminalId(2), TerminalId(3), false);
    assert_eq!(
        crate::wire::decode::<Node>(&crate::wire::encode(&root)),
        Ok(root)
    );
}
