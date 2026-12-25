use super::*;

/// Coverage of each pixel of `c` drawn in a 9 by 18 cell.
fn rows(c: char) -> Vec<Vec<u8>> {
    let cover = coverage(c, 9, 18, 1).expect("drawn");
    cover.chunks(9).map(<[u8]>::to_vec).collect()
}

#[test]
fn a_braille_pattern_fills_only_its_dots() {
    let dots = |c: char| {
        let mut dots = Vec::new();
        let drawn = rows(c);
        for (column, x) in [2, 6].into_iter().enumerate() {
            for (row, y) in [2, 6, 11, 15].into_iter().enumerate() {
                if drawn[y][x] == 255 {
                    dots.push((column, row));
                }
            }
        }
        dots
    };
    assert_eq!(dots('\u{2801}'), [(0, 0)]);
    assert_eq!(dots('\u{2840}'), [(0, 3)]);
    assert_eq!(dots('\u{2880}'), [(1, 3)]);
    assert_eq!(dots('\u{28ff}').len(), 8);
    assert!(rows('\u{2800}').iter().flatten().all(|&cover| cover == 0));
}

#[test]
fn lines_reach_the_edges_they_join() {
    let cross = rows('┼');
    assert_eq!(cross[8][0], 255, "left edge");
    assert_eq!(cross[8][8], 255, "right edge");
    assert_eq!(cross[0][4], 255, "top edge");
    assert_eq!(cross[17][4], 255, "bottom edge");
    assert_eq!(cross[0][0], 0);

    let corner = rows('┌');
    assert_eq!(corner[8][8], 255);
    assert_eq!(corner[17][4], 255);
    assert_eq!(corner[8][0], 0, "nothing to the left");
    assert_eq!(corner[0][4], 0, "nothing above");
}

#[test]
fn half_blocks_split_the_cell() {
    let upper = rows('▀');
    assert_eq!(upper[0][0], 255);
    assert_eq!(upper[8][8], 255);
    assert_eq!(upper[9][0], 0);
    assert!((127..=128).contains(&rows('▒')[5][5]));
}

#[test]
fn rounded_corners_meet_the_lines_they_join() {
    let corner = rows('╭');
    assert!(corner[17][4] > 200, "down to the bottom edge");
    assert!(corner[8][8] > 200, "out to the right edge");
    assert_eq!(corner[0][4], 0, "nothing above");
    assert_eq!(corner[8][0], 0, "nothing to the left");
}

#[test]
fn letters_are_left_to_the_font() {
    assert!(shape('a').is_none());
    assert!(shape('═').is_none());
    assert!(shape('╭').is_some());
}
