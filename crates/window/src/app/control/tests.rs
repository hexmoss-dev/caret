use caret_protocol::TerminalId;

use super::*;

#[test]
fn a_pane_let_go_of_near_an_edge_goes_beside_and_in_the_middle_swaps() {
    let rect = Rect {
        x: 100,
        y: 100,
        width: 200,
        height: 100,
    };
    let target = TerminalId(7);
    assert_eq!(
        landing_in(rect, (110.0, 150.0), target),
        Landing::Beside(target, Side::Left)
    );
    assert_eq!(
        landing_in(rect, (200.0, 195.0), target),
        Landing::Beside(target, Side::Below)
    );
    assert_eq!(
        landing_in(rect, (200.0, 150.0), target),
        Landing::Swap(target)
    );
}
