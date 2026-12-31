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

fn two_tab_band_harness() -> Harness {
    let mut h = Harness::new(Config::default());
    h.driver.resize(800.0, 600.0);
    h.attach_single_tab(SessionId(1), TerminalId(1), "clean");
    h.deliver(Message::Frame {
        terminal: TerminalId(1),
        frame: above_row_frame(false),
    });
    h.deliver(Message::TabOpened {
        session: SessionId(1),
        index: 1,
        tab: caret_protocol::Tab {
            terminal: TerminalId(2),
            title: "scrolled".to_owned(),
            name: None,
        },
    });
    h.deliver(Message::Layout {
        session: SessionId(1),
        tab: TerminalId(2),
        root: Node::Split {
            vertical: true,
            share: WHOLE / 2,
            first: Box::new(Node::Pane {
                terminal: TerminalId(2),
            }),
            second: Box::new(Node::Pane {
                terminal: TerminalId(3),
            }),
        },
    });
    h.deliver(Message::Frame {
        terminal: TerminalId(2),
        frame: above_row_frame(true),
    });
    h.deliver(Message::Frame {
        terminal: TerminalId(3),
        frame: above_row_frame(true),
    });
    let _ = h.take_frames();
    h
}

#[test]
fn tab_switch_enter_holds_top_divider_clear_on_frame_zero() {
    use std::time::Duration;

    let mut h = two_tab_band_harness();
    let area = h.with_app(App::area).expect("pane area");

    h.driver.send(crate::app::view::Message::ShowTab(1));
    assert!(h.with_app(|app| app.chrome.scrolled_past_top));
    assert!(h.with_app(|app| app.top_band.is_moving()));
    assert!(h.with_app(|app| app.top_band_timer.is_some()));

    let frames = h.take_frames();
    let (job, _) = frames.last().expect("enter tab-switch frame");
    assert!(
        job.quads.iter().all(|quad| quad.y >= area.y as f32 - 0.5),
        "frame 0 of unscrolled->scrolled tab switch must not snap top divider above area.y={}",
        area.y
    );
    for pane in &job.panes {
        assert!((pane.constants.top_clip_y - area.y as f32).abs() < f32::EPSILON);
        assert!(
            pane.constants.top_alpha.abs() < f32::EPSILON,
            "frame 0 of enter switch must hide raw unblurred scrollback behind toolbar"
        );
    }

    // A matching server frame arriving mid-fade must not snap the transition.
    h.deliver(Message::Frame {
        terminal: TerminalId(2),
        frame: above_row_frame(true),
    });
    assert!(h.with_app(|app| app.top_band.is_moving()));
    let _ = h.take_frames();

    // Stepping midway fades both top_alpha and the top-strip split divider smoothly.
    h.with_app_mut(|app| {
        assert!(app.advance_top_band(Duration::from_millis(160)));
        app.dirty = true;
        app.draw();
    });
    let frames = h.take_frames();
    let (mid_job, _) = frames.last().expect("mid-enter frame");
    let mid_alpha = mid_job.panes[0].constants.top_alpha;
    assert!(
        mid_alpha > 0.05 && mid_alpha < 0.95,
        "mid-enter top_alpha must be strictly intermediate, got {mid_alpha}"
    );
    let top_divider = mid_job
        .quads
        .iter()
        .find(|quad| quad.y.abs() < 0.5 && (quad.height - area.y as f32).abs() < 0.5)
        .expect("mid-enter frame must emit a fading top-strip divider segment");
    let div_alpha = top_divider.color & 0xff;
    assert!(
        div_alpha > 0 && div_alpha < 0x26,
        "mid-enter top divider alpha must be attenuated, got {div_alpha:#x}"
    );

    // Settling restores full merged divider, disables top clipping, and disarms the timer.
    h.with_app_mut(|app| {
        assert!(app.advance_top_band(Duration::from_secs(2)));
        app.dirty = true;
        app.draw();
    });
    assert!(!h.with_app(|app| app.top_band.is_moving()));
    assert!(h.with_app(|app| app.top_band_timer.is_none()));
    let frames = h.take_frames();
    let (done_job, _) = frames.last().expect("settled enter frame");
    assert_eq!(done_job.panes[0].constants.top_clip_y, 0.0);
    assert_eq!(done_job.panes[0].constants.top_alpha, 1.0);
    let merged = base_divider_quad(&h);
    assert!(merged.y.abs() < f32::EPSILON);
    assert!((merged.height - (area.y + area.height) as f32).abs() < f32::EPSILON);
}

#[test]
fn tab_switch_exit_retains_departing_top_strip_and_divider_on_frame_zero() {
    use std::time::Duration;

    let mut h = two_tab_band_harness();
    let area = h.with_app(App::area).expect("pane area");

    h.driver.send(crate::app::view::Message::ShowTab(1));
    h.with_app_mut(|app| {
        app.advance_top_band(Duration::from_secs(2));
        app.dirty = true;
        app.draw();
    });
    assert!(!h.with_app(|app| app.top_band.is_moving()));
    let _ = h.take_frames();

    h.driver.send(crate::app::view::Message::ShowTab(0));
    assert!(!h.with_app(|app| app.chrome.scrolled_past_top));
    assert!(h.with_app(|app| app.top_band.is_moving()));
    assert!(h.with_app(|app| app.top_band_timer.is_some()));

    let frames = h.take_frames();
    let (job, _) = frames.last().expect("exit tab-switch frame");
    let departing_panes: Vec<_> = job
        .panes
        .iter()
        .filter(|pane| {
            pane.terminal != TerminalId(1).0
                && pane.drawn == pane.lines
                && pane.area.offset.y == 0
                && pane.area.extent.height == area.y as u32
        })
        .collect();
    assert_eq!(
        departing_panes.len(),
        2,
        "frame 0 of scrolled->unscrolled tab switch must retain both departing top-strip panes scissored to 0..area.y"
    );
    for pane in &departing_panes {
        assert!((pane.constants.top_clip_y - area.y as f32).abs() < f32::EPSILON);
        assert!((pane.constants.top_alpha - 1.0).abs() < 1e-4);
    }
    let live_pane = job
        .panes
        .iter()
        .find(|pane| pane.terminal == TerminalId(1).0)
        .expect("incoming live pane");
    assert_eq!(live_pane.constants.top_alpha, 0.0);
    let departing_divider = job
        .quads
        .iter()
        .find(|quad| quad.y.abs() < 0.5 && (quad.height - area.y as f32).abs() < 0.5)
        .expect("frame 0 of exit switch must retain departing top-strip divider in 0..area.y");
    assert_eq!(departing_divider.color & 0xff, 0x26);

    // Stepping midway fades departing strip and divider without re-uploading cell rows.
    h.with_app_mut(|app| {
        assert!(app.advance_top_band(Duration::from_millis(80)));
        app.dirty = true;
        app.draw();
    });
    let frames = h.take_frames();
    let (mid_job, _) = frames.last().expect("mid-exit frame");
    let mid_departing = mid_job
        .panes
        .iter()
        .find(|pane| pane.terminal != TerminalId(1).0)
        .expect("mid-exit departing pane");
    assert!(
        mid_departing.constants.top_alpha > 0.01 && mid_departing.constants.top_alpha < 0.99,
        "mid-exit departing alpha must attenuate, got {}",
        mid_departing.constants.top_alpha
    );
    assert!(
        mid_departing.row_lines.is_empty(),
        "subsequent departing frames must reuse mirrored cells without re-uploading"
    );

    // Settling drops departing panes, removes top divider, and disarms the timer.
    h.with_app_mut(|app| {
        assert!(app.advance_top_band(Duration::from_secs(2)));
        app.dirty = true;
        app.draw();
    });
    assert!(!h.with_app(|app| app.top_band.is_moving()));
    assert!(h.with_app(|app| app.top_band_timer.is_none()));
    assert!(!h.with_app(|app| app.top_band.has_departing()));
    let frames = h.take_frames();
    let (done_job, _) = frames.last().expect("settled exit frame");
    assert_eq!(done_job.panes.len(), 1);
    assert_eq!(done_job.panes[0].terminal, TerminalId(1).0);
    assert!(
        done_job
            .quads
            .iter()
            .all(|quad| quad.y >= area.y as f32 - 0.5),
        "settled exit frame must not retain any divider above area.y"
    );
}

#[test]
fn tab_switch_exit_mid_flight_reverses_smoothly_and_closing_scrolled_tab_fades_out() {
    use std::time::Duration;

    let mut h = two_tab_band_harness();
    let area = h.with_app(App::area).expect("pane area");

    h.driver.send(crate::app::view::Message::ShowTab(1));
    h.with_app_mut(|app| {
        app.advance_top_band(Duration::from_secs(2));
        app.dirty = true;
        app.draw();
    });

    h.driver.send(crate::app::view::Message::ShowTab(0));
    h.with_app_mut(|app| {
        app.advance_top_band(Duration::from_millis(80));
    });
    let mid_pos = h.with_app(|app| app.top_band.position());
    assert!(mid_pos > 0.1 && mid_pos < 0.9);
    let _ = h.take_frames();

    h.driver.send(crate::app::view::Message::ShowTab(1));
    assert!(h.with_app(|app| app.top_band.is_moving()));
    assert!(!h.with_app(|app| app.top_band.has_departing()));
    let frames = h.take_frames();
    let (rev_job, _) = frames.last().expect("reversed enter frame");
    assert_eq!(rev_job.panes.len(), 2);
    let rev_alpha = rev_job.panes[0].constants.top_alpha;
    assert!(
        rev_alpha > 0.01 && rev_alpha < 0.99,
        "reversal back to scrolled tab must continue from mid-flight alpha, got {rev_alpha}"
    );

    // Settle on scrolled tab 1, then close it -> reveals unscrolled tab 0 with smooth exit fade.
    h.with_app_mut(|app| {
        app.advance_top_band(Duration::from_secs(2));
        app.dirty = true;
        app.draw();
    });
    let _ = h.take_frames();
    h.deliver(Message::TabClosed {
        session: SessionId(1),
        terminal: TerminalId(2),
    });
    assert!(!h.with_app(|app| app.chrome.scrolled_past_top));
    assert!(h.with_app(|app| app.top_band.is_moving()));
    let frames = h.take_frames();
    let (close_job, _) = frames.last().expect("tab-closed exit frame");
    assert!(
        close_job.panes.iter().any(|pane| {
            pane.terminal != TerminalId(1).0
                && pane.drawn == pane.lines
                && pane.area.offset.y == 0
                && pane.area.extent.height == area.y as u32
        }),
        "closing a scrolled active tab onto an unscrolled tab must fade departing top strip"
    );
}

#[test]
fn same_band_tab_switch_keeps_top_band_settled_and_does_not_defer_direct_key() {
    use std::time::Duration;

    use meridian_toolkit::{Keysym, Modifiers};

    let mut h = two_tab_band_harness();
    h.deliver(Message::TabOpened {
        session: SessionId(1),
        index: 2,
        tab: caret_protocol::Tab {
            terminal: TerminalId(4),
            title: "scrolled-2".to_owned(),
            name: None,
        },
    });
    h.deliver(Message::Frame {
        terminal: TerminalId(4),
        frame: above_row_frame(true),
    });
    h.driver.send(crate::app::view::Message::ShowTab(1));
    h.with_app_mut(|app| {
        app.advance_top_band(Duration::from_secs(2));
        app.dirty = true;
        app.draw();
    });
    let _ = h.take_frames();

    // Direct Ctrl+Tab from scrolled tab 1 -> scrolled tab 2 keeps band settled and draws at once.
    let ctrl_tab = crate::app::tests::make_keystroke(
        Keysym::Tab,
        Some(Keysym::Tab),
        "",
        Modifiers {
            control: true,
            ..Modifiers::default()
        },
    );
    h.driver.with(|window| {
        window.app.borrow_mut().keystroke(&ctrl_tab);
    });
    assert!(!h.with_app(|app| app.top_band.is_moving()));
    assert!(h.with_app(|app| app.top_band_timer.is_none()));
    let frames = h.take_frames();
    let (job, _) = frames
        .last()
        .expect("same-band direct key switch must submit immediately");
    assert_eq!(job.panes.len(), 1);
    assert_eq!(job.panes[0].terminal, TerminalId(4).0);
    assert_eq!(job.panes[0].constants.top_clip_y, 0.0);
    assert_eq!(job.panes[0].constants.top_alpha, 1.0);
}

#[test]
fn direct_keyboard_tab_switch_defers_frame_until_changed_updates_header_band() {
    use std::time::Duration;

    use meridian_toolkit::{Keysym, Modifiers};

    let mut h = two_tab_band_harness();
    let ctrl_tab = crate::app::tests::make_keystroke(
        Keysym::Tab,
        Some(Keysym::Tab),
        "",
        Modifiers {
            control: true,
            ..Modifiers::default()
        },
    );

    // Direct keystroke (without settling Message::Changed yet) must not race ahead of the header band.
    h.driver.with(|window| {
        window.app.borrow_mut().keystroke(&ctrl_tab);
    });
    assert!(h.with_app(|app| app.chrome.scrolled_past_top));
    assert!(
        h.take_frames().is_empty(),
        "direct keyboard tab switch that toggles scrolled_past_top must wait for Message::Changed before submitting a frame"
    );

    // Fallback ticks and prior frame completions must not advance top_band before Message::Changed.
    h.driver.with(|window| {
        let mut app = window.app.borrow_mut();
        app.advance_clock(Duration::from_millis(120));
        app.tick_top_band();
        app.step_top_band_from_frame_done();
    });
    assert!(
        h.take_frames().is_empty(),
        "deferred tab switch must stay suppressed across fallback ticks and prior frame_done"
    );

    // Settling delivers Message::Changed and submits the synchronized frame.
    h.driver.settle();
    let frames = h.take_frames();
    let (job, _) = frames
        .last()
        .expect("settling Message::Changed must submit the deferred synchronized frame");
    assert!(
        job.panes
            .iter()
            .all(|pane| pane.constants.top_alpha.abs() < f32::EPSILON),
        "synchronized frame 0 after Message::Changed must begin at top_alpha == 0.0"
    );
}

#[test]
fn alt_screen_incoming_tab_does_not_bleed_above_area_y_during_exit_fade() {
    use std::time::Duration;

    let mut h = two_tab_band_harness();
    let area = h.with_app(App::area).expect("pane area");
    h.deliver(Message::Frame {
        terminal: TerminalId(1),
        frame: wire_frame(&["vim"], Some((0, 0)), 5, 0, Mode::ALT_SCREEN),
    });
    h.driver.send(crate::app::view::Message::ShowTab(1));
    h.with_app_mut(|app| {
        app.advance_top_band(Duration::from_secs(2));
        app.dirty = true;
        app.draw();
    });
    let _ = h.take_frames();

    h.driver.send(crate::app::view::Message::ShowTab(0));
    let frames = h.take_frames();
    let (job, _) = frames.last().expect("exit to alt-screen frame");
    let alt_pane = job
        .panes
        .iter()
        .find(|pane| pane.terminal == TerminalId(1).0)
        .expect("alt-screen live pane");
    assert!((alt_pane.constants.top_clip_y - area.y as f32).abs() < f32::EPSILON);
    assert_eq!(alt_pane.constants.top_alpha, 0.0);
    assert!(
        job.panes
            .iter()
            .any(|pane| pane.terminal != TerminalId(1).0 && pane.drawn == pane.lines),
        "departing top strip from scrolled tab must fade over alt-screen tab's top band"
    );
}
