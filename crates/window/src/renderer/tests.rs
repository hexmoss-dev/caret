use super::damage::{Reach, changed_rects, top_band_change_rect};
use super::*;

const EXTENT: vk::Extent2D = vk::Extent2D {
    width: 100,
    height: 200,
};

fn pane() -> Constants {
    Constants {
        cell_width: 8,
        cell_height: 10,
        origin_x: 20,
        origin_y: 50,
        ..Constants::default()
    }
}

/// Each rectangle's top and bottom.
fn spans(lines: &[bool], reach: Reach) -> Vec<(i32, i32)> {
    changed_rects(lines.iter().copied(), &pane(), reach, EXTENT)
        .iter()
        .inspect(|rect| {
            assert_eq!((rect.offset.x, rect.extent.width), (0, 100));
        })
        .map(|rect| (rect.offset.y, rect.offset.y + rect.extent.height as i32))
        .collect()
}

#[test]
fn each_changed_row_is_one_rectangle_and_neighbours_join() {
    let reach = Reach::default();
    assert_eq!(spans(&[false, false], reach), []);
    assert_eq!(spans(&[false, true, false], reach), [(60, 70)]);
    assert_eq!(
        spans(&[true, true, false, true], reach),
        [(50, 70), (80, 90)]
    );
}

#[test]
fn a_row_takes_in_what_its_glyphs_can_reach() {
    let mut reach = Reach::default();
    // Three pixels above the cell, and six below one that is ten tall.
    let halves = |low: i32, high: i32| (low as u32 & 0xffff) | ((high as u32) << 16);
    reach.take_in(&GpuGlyph {
        offset: halves(0, -3),
        size: halves(8, 19),
        ..GpuGlyph::default()
    });
    assert_eq!(spans(&[false, true], reach), [(57, 76)]);
    // What the rows around it reach joins them.
    assert_eq!(spans(&[true, false, true], reach), [(47, 66), (67, 86)]);
}

#[test]
fn rows_past_the_image_are_cut_off_at_its_edge() {
    let reach = Reach {
        above: 60,
        below: 400,
    };
    assert_eq!(spans(&[true], reach), [(0, 200)]);
}

#[test]
fn only_the_cursor_can_change_without_all_of_a_pane_changing() {
    let moved = Constants {
        cursor_column: 4,
        cursor_line: 2,
        cursor_shape: 1,
        cursor_color: 7,
        first: 100,
        pass: 1,
        ..pane()
    };
    assert_eq!(pane().without_cursor(), moved.without_cursor());
    let elsewhere = Constants {
        origin_x: 21,
        ..pane()
    };
    assert_ne!(pane().without_cursor(), elsewhere.without_cursor());
    let faded = Constants {
        top_clip_y: 56.0,
        top_alpha: 0.5,
        ..pane()
    };
    assert_ne!(pane().without_cursor(), faded.without_cursor());
    assert_eq!(
        pane().without_cursor().without_top_band(),
        faded.without_cursor().without_top_band()
    );
}

#[test]
fn top_band_alpha_changes_damage_only_the_clipped_top_strip() {
    let settled = Constants {
        top_clip_y: 0.0,
        top_alpha: 1.0,
        ..pane()
    };
    let start = Constants {
        top_clip_y: 56.0,
        top_alpha: 0.0,
        ..pane()
    };
    let mid = Constants {
        top_clip_y: 56.0,
        top_alpha: 0.4,
        ..pane()
    };

    assert!(top_band_change_rect(mid, mid, EXTENT).is_none());
    let step = top_band_change_rect(start, mid, EXTENT).expect("band damage on alpha step");
    assert_eq!(
        (
            step.offset.x,
            step.offset.y,
            step.extent.width,
            step.extent.height
        ),
        (0, 0, EXTENT.width, 56)
    );
    let finish = top_band_change_rect(mid, settled, EXTENT).expect("band damage on settle");
    assert_eq!(
        (
            finish.offset.x,
            finish.offset.y,
            finish.extent.width,
            finish.extent.height
        ),
        (0, 0, EXTENT.width, 56)
    );
    assert!(
        top_band_change_rect(
            Constants {
                top_alpha: 0.2,
                ..settled
            },
            settled,
            EXTENT
        )
        .is_none()
    );
}
