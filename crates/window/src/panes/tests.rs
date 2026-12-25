use super::*;

fn tree() -> Node {
    // 1 on the left; 2 over 3 on the right.
    let mut root = Node::Pane {
        terminal: TerminalId(1),
    };
    root.split(TerminalId(1), TerminalId(2), true);
    root.split(TerminalId(2), TerminalId(3), false);
    root
}

const AREA: Rect = Rect {
    x: 10,
    y: 20,
    width: 210,
    height: 110,
};

#[test]
fn panes_share_the_room_around_their_dividers() {
    let placed = place(&tree(), AREA, 10);
    assert_eq!(
        placed.panes,
        [
            (
                TerminalId(1),
                Rect {
                    x: 10,
                    y: 20,
                    width: 100,
                    height: 110
                }
            ),
            (
                TerminalId(2),
                Rect {
                    x: 120,
                    y: 20,
                    width: 100,
                    height: 50
                }
            ),
            (
                TerminalId(3),
                Rect {
                    x: 120,
                    y: 80,
                    width: 100,
                    height: 50
                }
            ),
        ]
    );
    let divider = placed.dividers_at((115.0, 50.0), 0.0)[0];
    assert_eq!(divider.before, TerminalId(2));
    assert_eq!(divider.share_at(115.0, 10), WHOLE / 2);
    assert_eq!(divider.share_at(65.0, 10), WHOLE / 4);
    assert_eq!(placed.pane_at((130.0, 100.0)), Some(TerminalId(3)));
    assert_eq!(placed.pane_at((115.0, 100.0)), None);
}

#[test]
fn a_pane_has_edges_only_along_the_dividers_beside_it() {
    let placed = place(&tree(), AREA, 10);
    let edges = |terminal| placed.edges(placed.rect(TerminalId(terminal)).unwrap());
    let sides = |terminal| -> Vec<(bool, Rect)> {
        edges(terminal)
            .iter()
            .map(|edge| (edge.vertical, edge.side))
            .collect()
    };
    let upright = Rect {
        x: 110,
        y: 20,
        width: 10,
        height: 110,
    };
    let level = Rect {
        x: 120,
        y: 70,
        width: 100,
        height: 10,
    };
    assert_eq!(sides(1), [(true, upright)]);
    let beside_two = Rect {
        height: 50,
        ..upright
    };
    assert_eq!(sides(2), [(true, beside_two), (false, level)]);
    // Joined at the corner where there is room, kept in by the edge of the panes.
    let two = edges(2);
    assert_eq!(two[0].reaching(5, AREA).height, 55);
    assert_eq!(two[0].reaching(5, AREA).y, 20);
    assert_eq!(two[1].reaching(5, AREA).x, 115);
    assert_eq!(two[1].reaching(5, AREA).width, 105);
    assert_eq!(two[1].reaching(5, two[1].gap), level);
}

#[test]
fn a_drag_from_where_two_dividers_meet_moves_both() {
    let mut root = tree();
    let placed = place(&root, AREA, 10);
    let held = placed.dividers_at((115.0, 75.0), 0.0);
    assert_eq!(held.len(), 2);
    for divider in &held {
        assert!(root.divide(divider.before, divider.share_under((65.0, 50.0), 10)));
    }
    let moved = place(&root, AREA, 10);
    assert_eq!(moved.rect(TerminalId(1)).unwrap().width, 50);
    assert_eq!(moved.rect(TerminalId(2)).unwrap().height, 25);
}

#[test]
fn a_junction_reaches_a_little_past_its_square_and_no_further() {
    let placed = place(&tree(), AREA, 10);
    assert_eq!(placed.dividers_at((125.0, 65.0), 5.0).len(), 2);
    assert_eq!(placed.dividers_at((125.0, 65.0), 4.0).len(), 0);
    assert_eq!(placed.dividers_at((115.0, 50.0), 5.0).len(), 1);
    assert_eq!(placed.dividers_at((130.0, 100.0), 5.0).len(), 0);
}

#[test]
fn dividers_lined_up_across_a_junction_move_together() {
    let grid = |right_share| {
        let mut root = Node::Pane {
            terminal: TerminalId(1),
        };
        root.split(TerminalId(1), TerminalId(2), true);
        root.split(TerminalId(1), TerminalId(3), false);
        root.split(TerminalId(2), TerminalId(4), false);
        root.divide(TerminalId(4), right_share);
        root
    };
    let held = place(&grid(WHOLE / 2), AREA, 10).dividers_at((115.0, 75.0), 0.0);
    assert_eq!(held.len(), 3);
    let held = place(&grid(WHOLE / 4), AREA, 10).dividers_at((115.0, 75.0), 0.0);
    assert_eq!(held.len(), 2);
}

#[test]
fn the_pane_beside_is_found_each_way() {
    let placed = place(&tree(), AREA, 10);
    let next = |from, direction| neighbour(&placed, TerminalId(from), direction);
    assert_eq!(next(1, Direction::Right), Some(TerminalId(2)));
    assert_eq!(next(3, Direction::Left), Some(TerminalId(1)));
    assert_eq!(next(2, Direction::Down), Some(TerminalId(3)));
    assert_eq!(next(3, Direction::Up), Some(TerminalId(2)));
    assert_eq!(next(1, Direction::Left), None);
    assert_eq!(next(1, Direction::Up), None);
}

#[test]
fn a_pane_resizes_by_the_edge_towards_the_key_or_else_its_other_edge() {
    let root = tree();
    let area = Rect {
        x: 0,
        y: 0,
        width: 210,
        height: 110,
    };
    let placed = place(&root, area, 10);
    let left = placed.rect(TerminalId(1)).unwrap();
    let top_right = placed.rect(TerminalId(2)).unwrap();
    let before = |divider: Option<Divider>| divider.map(|divider| divider.before);
    assert_eq!(before(edge(&placed, left, true, true)), Some(TerminalId(2)));
    assert_eq!(
        before(edge(&placed, left, true, false)),
        Some(TerminalId(2))
    );
    assert_eq!(before(edge(&placed, left, false, true)), None);
    assert_eq!(
        before(edge(&placed, top_right, false, false)),
        Some(TerminalId(3))
    );
}

#[test]
fn a_step_of_a_cell_moves_a_divider_by_a_cell() {
    let mut root = tree();
    let area = Rect {
        x: 0,
        y: 0,
        width: 109,
        height: 27,
    };
    let width = |root: &Node| place(root, area, 1).rect(TerminalId(1)).unwrap().width;
    let before = width(&root);
    let (divider, share) = resized(
        &place(&root, area, 1),
        TerminalId(1),
        Direction::Right,
        (1.0, 1.0),
        1,
    )
    .unwrap();
    assert!(root.divide(divider.before, share));
    assert_eq!(width(&root), before + 1);
}
