use super::*;

#[test]
fn shelves_fill_left_to_right_then_open_below() {
    let mut shelves = Shelves::default();
    assert_eq!(shelves.place(10, 20), Some((0, 0)));
    assert_eq!(shelves.place(10, 30), Some((11, 0)));
    assert_eq!(shelves.place(SIZE - 20, 5), Some((0, 31)));
    assert_eq!(shelves.place(SIZE + 1, 1), None);
}

#[test]
fn a_full_atlas_takes_nothing_more() {
    let mut shelves = Shelves::default();
    assert_eq!(shelves.place(SIZE - 1, SIZE - 1), Some((0, 0)));
    assert_eq!(shelves.place(1, 1), None);
}
