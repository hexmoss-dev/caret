use caret_protocol::layout::{Node, WHOLE};
use caret_protocol::{
    Cell as WireCell, CellFlags, Frame, Glyph, GlyphText, Message, Mode, Rgb, Row as WireRow,
    SessionId, TerminalId,
};
use meridian_toolkit::Cursor;

use crate::app::App;
use crate::app::tests::{Harness, wire_frame};
use crate::config::Config;
use crate::renderer::Quad;

fn vertical_split() -> Node {
    Node::Split {
        vertical: true,
        share: WHOLE / 2,
        first: Box::new(Node::Pane {
            terminal: TerminalId(1),
        }),
        second: Box::new(Node::Pane {
            terminal: TerminalId(2),
        }),
    }
}

fn vertical_split_harness() -> Harness {
    let mut h = Harness::new(Config::default());
    h.driver.resize(800.0, 600.0);
    h.attach_single_tab(SessionId(1), TerminalId(1), "zsh");
    h.deliver(Message::Layout {
        session: SessionId(1),
        tab: TerminalId(1),
        root: vertical_split(),
    });
    h.deliver(Message::Frame {
        terminal: TerminalId(1),
        frame: wire_frame(&["left"], Some((0, 4)), 0, 0, Mode::empty()),
    });
    h.deliver(Message::Frame {
        terminal: TerminalId(2),
        frame: wire_frame(&["right"], Some((0, 5)), 0, 0, Mode::empty()),
    });
    h
}

fn above_row_frame(populated: bool) -> Frame {
    let mut frame = wire_frame(&["prompt"], Some((0, 6)), 5, 0, Mode::empty());
    let above_line = frame.lines + 1;
    let cells = if populated {
        vec![WireCell {
            column: 0,
            glyph: Some(Glyph {
                text: GlyphText::Char('x'),
                style: 0,
                wide: false,
            }),
            fg: Rgb::from_u32(0xffffff),
            bg: Rgb::from_u32(0x1d1d20),
            underline: Rgb::from_u32(0xffffff),
            flags: CellFlags::empty(),
        }]
    } else {
        Vec::new()
    };
    frame.rows.push(WireRow {
        line: above_line,
        cells,
    });
    frame
}

fn base_divider_quad(h: &Harness) -> Quad {
    h.with_app(|app| app.dividers(&app.placed())[0])
}

#[test]
fn vertical_split_divider_starts_at_area_y_without_scrollback() {
    let mut h = vertical_split_harness();
    let area = h.with_app(App::area).expect("pane area");
    assert!(h.with_app(|app| app.chrome.header_bar));
    assert!(h.with_app(App::top_inset) > 0);
    assert!(area.y > 0);
    assert!(!h.with_app(App::has_output_under_toolbar));
    assert!(!h.with_app(|app| app.chrome.scrolled_past_top));

    let divider = base_divider_quad(&h);
    assert!((divider.y - area.y as f32).abs() < f32::EPSILON);
    assert!((divider.height - area.height as f32).abs() < f32::EPSILON);

    let frames = h.take_frames();
    let (job, _) = frames.last().expect("rendered split frame");
    assert!(
        job.quads.iter().all(|quad| quad.y >= area.y as f32 - 0.5),
        "no divider quad may extend above area.y={} without scrollback",
        area.y
    );
}

#[test]
fn vertical_split_divider_extends_to_top_only_while_output_flows_under_toolbar() {
    let mut h = vertical_split_harness();
    let area = h.with_app(App::area).expect("pane area");

    h.deliver(Message::Frame {
        terminal: TerminalId(1),
        frame: above_row_frame(true),
    });
    assert!(h.with_app(App::has_output_under_toolbar));
    assert!(h.with_app(|app| app.chrome.scrolled_past_top));
    assert!(
        h.driver
            .drawn_background_of_key("scrolled-header-band")
            .is_some()
    );
    let divider = base_divider_quad(&h);
    assert!(divider.y.abs() < f32::EPSILON);
    assert!((divider.height - (area.y + area.height) as f32).abs() < f32::EPSILON);

    // Entering alt-screen clears under-toolbar output and pulls the divider back to area.y.
    h.deliver(Message::Frame {
        terminal: TerminalId(1),
        frame: wire_frame(&["vim"], Some((0, 0)), 5, 0, Mode::ALT_SCREEN),
    });
    assert!(!h.with_app(App::has_output_under_toolbar));
    assert!(!h.with_app(|app| app.chrome.scrolled_past_top));
    let divider = base_divider_quad(&h);
    assert!((divider.y - area.y as f32).abs() < f32::EPSILON);
    assert!((divider.height - area.height as f32).abs() < f32::EPSILON);

    // Restoring scrollback extends the divider again, then clearing above rows retracts it.
    h.deliver(Message::Frame {
        terminal: TerminalId(1),
        frame: above_row_frame(true),
    });
    assert!(base_divider_quad(&h).y.abs() < f32::EPSILON);

    h.deliver(Message::Frame {
        terminal: TerminalId(1),
        frame: above_row_frame(false),
    });
    assert!(!h.with_app(App::has_output_under_toolbar));
    assert!(!h.with_app(|app| app.chrome.scrolled_past_top));
    let divider = base_divider_quad(&h);
    assert!((divider.y - area.y as f32).abs() < f32::EPSILON);
    assert!((divider.height - area.height as f32).abs() < f32::EPSILON);
}

#[test]
fn vertical_split_divider_pointer_hit_testing_stays_below_toolbar() {
    let mut h = vertical_split_harness();
    h.deliver(Message::Frame {
        terminal: TerminalId(1),
        frame: above_row_frame(true),
    });
    let area = h.with_app(App::area).expect("pane area");
    let gap = h.with_app(|app| app.placed().dividers[0].gap);
    let div_x = f64::from(gap.x) + f64::from(gap.width) / 2.0;

    // Above area.y (in the toolbar strip), divider hit-testing and resize cursor stay off.
    h.with_app_mut(|app| app.pointer_moved((div_x, f64::from(area.y) / 2.0)));
    assert!(h.with_app(|app| app.dividers_under_pointer().is_empty()));
    assert_ne!(h.with_app(|app| app.cursor.get()), Cursor::ColumnResize);

    // Inside area, the pointer grabs the vertical divider and shows ColumnResize.
    h.with_app_mut(|app| {
        app.pointer_moved((div_x, f64::from(area.y) + f64::from(area.height) / 2.0));
    });
    assert_eq!(h.with_app(|app| app.dividers_under_pointer().len()), 1);
    assert_eq!(h.with_app(|app| app.cursor.get()), Cursor::ColumnResize);

    // Even when a T-junction sits flush with area.y, points above area.y never grab dividers.
    let tight_junction = Node::Split {
        vertical: false,
        share: 1,
        first: Box::new(vertical_split()),
        second: Box::new(Node::Pane {
            terminal: TerminalId(3),
        }),
    };
    h.deliver(Message::Layout {
        session: SessionId(1),
        tab: TerminalId(1),
        root: tight_junction,
    });
    h.with_app_mut(|app| app.pointer_moved((div_x, f64::from(area.y - 1))));
    assert!(h.with_app(|app| app.dividers_under_pointer().is_empty()));
}

#[test]
fn focus_pane_unzoom_syncs_scrolled_past_top_for_newly_focused_top_pane() {
    let mut h = Harness::new(Config::default());
    h.driver.resize(800.0, 600.0);
    h.attach_single_tab(SessionId(1), TerminalId(1), "zsh");
    let hsplit = Node::Split {
        vertical: false,
        share: WHOLE / 2,
        first: Box::new(Node::Pane {
            terminal: TerminalId(1),
        }),
        second: Box::new(Node::Pane {
            terminal: TerminalId(2),
        }),
    };
    h.deliver(Message::Layout {
        session: SessionId(1),
        tab: TerminalId(1),
        root: hsplit,
    });
    h.deliver(Message::Frame {
        terminal: TerminalId(1),
        frame: wire_frame(&["top"], Some((0, 3)), 10, 0, Mode::empty()),
    });
    h.deliver(Message::Frame {
        terminal: TerminalId(2),
        frame: wire_frame(&["bottom"], Some((0, 6)), 0, 0, Mode::empty()),
    });
    assert!(h.with_app(|app| app.chrome.scrolled_past_top));

    h.with_app_mut(|app| app.focus_pane(TerminalId(2)));
    h.with_app_mut(App::toggle_zoom);
    assert!(!h.with_app(|app| app.chrome.scrolled_past_top));

    h.with_app_mut(|app| app.focus_pane(TerminalId(1)));
    assert!(h.with_app(App::has_output_under_toolbar));
    assert!(h.with_app(|app| app.chrome.scrolled_past_top));
}
