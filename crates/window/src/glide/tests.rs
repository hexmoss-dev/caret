use super::*;

const FRAME: Duration = Duration::from_micros(16_667);

/// Steps a frame at a time, as if the server answered at once, until it is done, and
/// gives the positions it went through.
fn run(glide: &mut Glide, now: &mut Instant) -> Vec<f64> {
    let mut positions = Vec::new();
    for _ in 0..600 {
        *now += FRAME;
        glide.step(*now);
        glide.ask(*now);
        glide.shown(glide.asked, *now);
        positions.push(glide.position);
        if glide.is_done() {
            return positions;
        }
    }
    panic!("it never ended: {glide:?}");
}

#[test]
fn it_ends_exactly_on_the_row_it_was_sent_to_without_going_past() {
    let mut now = Instant::now();
    let mut glide = Glide::new(10, now);
    glide.turn(6.0, 100, now);
    let positions = run(&mut glide, &mut now);
    assert_eq!(positions.last().copied(), Some(16.0));
    assert_eq!(glide.asked, 16);
    assert!(
        positions.windows(2).all(|pair| pair[0] <= pair[1]),
        "{positions:?}"
    );
    assert!(positions.iter().all(|&position| position <= 16.0));
}

#[test]
fn it_starts_right_away_and_is_nearly_there_in_its_response() {
    let mut now = Instant::now();
    let mut glide = Glide::new(0, now);
    glide.turn(10.0, 100, now);
    let positions = run(&mut glide, &mut now);
    assert!(positions[0] > 0.0);
    let at_response = positions[(RESPONSE / FRAME.as_secs_f64()) as usize];
    assert!(at_response > 9.8, "{at_response}");
    assert!(positions.len() < 60, "{}", positions.len());
}

#[test]
fn another_notch_on_the_way_keeps_its_speed() {
    let mut now = Instant::now();
    let mut glide = Glide::new(0, now);
    glide.turn(3.0, 100, now);
    now += FRAME * 6;
    glide.step(now);
    let speed = glide.velocity;
    assert!(speed > 0.0);
    glide.turn(3.0, 100, now);
    assert!((glide.velocity - speed).abs() < f64::EPSILON);
    assert_eq!(run(&mut glide, &mut now).last().copied(), Some(6.0));
}

#[test]
fn the_time_between_steps_does_not_change_where_it_is() {
    let start = Instant::now();
    let mut often = Glide::new(0, start);
    let mut rarely = Glide::new(0, start);
    often.turn(20.0, 100, start);
    rarely.turn(20.0, 100, start);
    for frame in 1..=12 {
        often.step(start + FRAME * frame);
    }
    rarely.step(start + FRAME * 12);
    assert!((often.position - rarely.position).abs() < 1e-9);
    assert!((often.velocity - rarely.velocity).abs() < 1e-9);
}

#[test]
fn it_stays_within_the_history() {
    let mut now = Instant::now();
    let mut glide = Glide::new(2, now);
    glide.turn(-10.0, 100, now);
    assert_eq!(run(&mut glide, &mut now).last().copied(), Some(0.0));
    glide.turn(500.0, 7, now);
    assert_eq!(run(&mut glide, &mut now).last().copied(), Some(7.0));
}

#[test]
fn the_rows_asked_for_always_cover_where_it_is_drawn() {
    let mut now = Instant::now();
    let mut glide = Glide::new(5, now);
    glide.turn(30.0, 100, now);
    for _ in 0..40 {
        now += FRAME;
        glide.step(now);
        glide.ask(now);
        glide.shown(glide.asked, now);
        let shift = f64::from(glide.asked) - glide.position;
        assert!((0.0..1.0).contains(&shift), "{shift}");
        assert!((glide.shift(glide.asked) - shift).abs() < f64::EPSILON);
    }
}

#[test]
fn rows_not_there_yet_hold_it_in_what_the_rows_can_show() {
    let now = Instant::now();
    let mut glide = Glide::new(5, now);
    glide.position = 7.5;
    assert!(glide.shift(5) == 0.0, "the rows above have not come");
    glide.position = 2.5;
    assert!(
        (glide.shift(5) - 1.0).abs() < f64::EPSILON,
        "one row is what there is"
    );
}

#[test]
fn a_finger_moves_it_at_once_and_it_ends_on_a_row_once_left() {
    let mut now = Instant::now();
    let mut glide = Glide::new(5, now);
    glide.drag(1.25, 100, now);
    assert!((glide.position - 6.25).abs() < f64::EPSILON);
    assert!(!glide.is_moving(), "it stays where the finger is");
    assert!(!glide.left_between_rows(now));
    now += REST;
    assert!(glide.left_between_rows(now));
    glide.rest(now);
    assert_eq!(run(&mut glide, &mut now).last().copied(), Some(6.0));
}

#[test]
fn a_press_at_speed_stops_it_on_the_nearest_row() {
    let mut now = Instant::now();
    let mut glide = Glide::new(0, now);
    glide.turn(40.0, 100, now);
    now += FRAME * 6;
    glide.step(now);
    let pressed_at = glide.position;
    assert!(glide.velocity > 30.0, "{glide:?}");
    glide.settle(now);
    let positions = run(&mut glide, &mut now);
    assert!(
        positions.iter().all(|&at| (at - pressed_at).abs() <= 0.5),
        "{pressed_at} {positions:?}"
    );
}

#[test]
fn a_notch_ending_between_rows_goes_on_to_the_row_nearest_its_end() {
    let mut now = Instant::now();
    let mut glide = Glide::new(0, now);
    glide.turn(5.1, 100, now);
    now += REST;
    glide.step(now);
    assert!(glide.position < 4.0, "{glide:?}");
    assert!(glide.left_between_rows(now));
    glide.rest(now);
    assert_eq!(run(&mut glide, &mut now).last().copied(), Some(5.0));
}

#[test]
fn the_view_moving_by_itself_moves_it_along() {
    let mut now = Instant::now();
    let mut glide = Glide::new(5, now);
    glide.turn(4.0, 100, now);
    glide.shown(8, now);
    assert!(
        (glide.target - 12.0).abs() < f64::EPSILON,
        "history grew by three"
    );
    glide.shown(6, now);
    assert!((glide.target - 10.0).abs() < f64::EPSILON, "two lines went");
    assert_eq!(run(&mut glide, &mut now).last().copied(), Some(10.0));
}

#[test]
fn a_view_sent_to_the_bottom_on_its_way_up_stays_there() {
    let mut now = Instant::now();
    let mut glide = Glide::new(5, now);
    glide.turn(40.0, 100, now);
    now += FRAME * 3;
    glide.step(now);
    glide.ask(now);
    glide.shown(glide.asked, now);
    glide.shown(0, now);
    assert_eq!(glide.ask(now), 0);
    assert_eq!(run(&mut glide, &mut now).last().copied(), Some(0.0));
    assert!(glide.is_done());
}

#[test]
fn a_stale_frame_is_waited_past_and_a_view_that_never_arrives_is_believed() {
    let mut now = Instant::now();
    let mut glide = Glide::new(5, now);
    glide.turn(4.0, 100, now);
    now += FRAME * 8;
    glide.step(now);
    glide.ask(now);
    let asked = glide.asked;
    assert!(asked > 5);
    glide.shown(5, now);
    assert_eq!(glide.asked, asked, "the old frame was on its way");
    assert!(glide.is_waiting());
    now += PATIENCE;
    glide.shown(5, now);
    assert_eq!(glide.asked, 5);
    assert!(!glide.is_waiting());
}
