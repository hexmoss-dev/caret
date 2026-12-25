use super::*;

#[test]
fn a_finger_that_stays_near_where_it_came_down_is_a_tap() {
    assert!(!strayed((100.0, 100.0), (105.0, 104.0)));
    assert!(strayed((100.0, 100.0), (100.0, 109.0)));
}
