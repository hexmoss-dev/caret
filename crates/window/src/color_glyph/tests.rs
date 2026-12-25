use super::*;

const RED: Pixel = [1.0, 0.0, 0.0, 1.0];
const BLUE: Pixel = [0.0, 0.0, 1.0, 1.0];

#[track_caller]
fn same(a: Pixel, b: Pixel) {
    let close = a.iter().zip(&b).all(|(a, b)| (a - b).abs() < 1e-5);
    assert!(close, "{a:?} and {b:?}");
}

#[test]
fn a_gradient_goes_between_its_stops_and_past_them_as_it_extends() {
    let stops = [(0.0, RED), (1.0, BLUE)];
    same(along(&stops, Extend::Pad, 0.5), [0.5, 0.0, 0.5, 1.0]);
    same(along(&stops, Extend::Pad, 3.0), BLUE);
    same(along(&stops, Extend::Repeat, 1.25), [0.75, 0.0, 0.25, 1.0]);
    same(along(&stops, Extend::Reflect, 1.25), [0.25, 0.0, 0.75, 1.0]);
}

#[test]
fn a_radial_gradient_of_one_centre_goes_by_the_distance_from_it() {
    assert_eq!(radial((5.0, 0.0), (0.0, 0.0), 0.0, 10.0), Some(0.5));
    assert_eq!(radial((10.0, 0.0), (0.0, 0.0), 0.0, 10.0), Some(1.0));
}

#[test]
fn a_layer_composited_in_keeps_only_what_is_under_it() {
    let half = [0.5, 0.0, 0.0, 0.5];
    same(
        composite(CompositeMode::SrcIn, half, BLUE),
        [0.0, 0.0, 0.5, 0.5],
    );
    same(composite(CompositeMode::DestOut, RED, BLUE), [0.0; 4]);
    same(composite(CompositeMode::SrcOver, RED, BLUE), BLUE);
}

#[test]
fn inverting_a_transform_brings_a_point_back() {
    let transform = Transform {
        xx: 2.0,
        yx: 0.5,
        xy: -1.0,
        yy: 3.0,
        dx: 7.0,
        dy: -4.0,
    };
    let inverse = invert(transform).expect("it is not flat");
    let (x, y) = apply(transform, 3.0, 5.0);
    let (x, y) = apply(inverse, x, y);
    assert!((x - 3.0).abs() < 1e-4 && (y - 5.0).abs() < 1e-4);
}

#[test]
fn stops_with_straight_alpha_become_bytes_with_the_colour_apart() {
    assert_eq!(straight([0.5, 0.0, 0.0, 0.5]), [255, 0, 0, 128]);
    assert_eq!(straight([0.0; 4]), [0; 4]);
}
