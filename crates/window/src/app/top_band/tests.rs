use std::time::{Duration, Instant};

use super::{DepartingTopBand, TopBand};
use crate::panes::Rect;

fn empty_departing(area: Rect, atlas_generation: u64) -> DepartingTopBand {
    DepartingTopBand {
        area,
        atlas_generation,
        panes: Vec::new(),
        dividers: vec![(394, 12)],
    }
}

/// Models dark-theme composited luminance behind a frosted header band at opacity `b`
/// when terminal content in `y < area.y` is attenuated by `c = TopBand::optical_alpha(b)`.
fn composited_luminance(b: f64) -> f64 {
    let page_bg = 20.0;
    let raw_text = 240.0;
    let frosted_text = 71.0;
    let c = f64::from(TopBand::optical_alpha(b));
    page_bg + c * ((1.0 - b) * (raw_text - page_bg) + b * (frosted_text - page_bg))
}

#[test]
fn enter_and_exit_trajectories_are_monotonic_and_avoid_raw_text_flash() {
    let t0 = Instant::now();
    let mut band = TopBand::default();
    band.animate_to(true, None, t0);
    assert!(band.is_moving());
    assert_eq!(band.live_alpha(), 0.0);

    let mut prev_alpha = band.live_alpha();
    let mut prev_lum = composited_luminance(band.position());
    let mut max_unblurred_leak = 0.0_f64;
    for step in 1..=60 {
        let now = t0 + Duration::from_millis(step * 16);
        band.step(now);
        let alpha = band.live_alpha();
        let pos = band.position();
        let lum = composited_luminance(pos);
        assert!(
            alpha >= prev_alpha - 1e-6,
            "enter alpha must increase monotonically: {prev_alpha} -> {alpha}"
        );
        assert!(
            lum >= prev_lum - 1e-4 && lum <= 71.1,
            "enter luminance must stay monotonic without raw flash: {prev_lum} -> {lum}"
        );
        max_unblurred_leak = max_unblurred_leak.max((1.0 - pos) * f64::from(alpha));
        prev_alpha = alpha;
        prev_lum = lum;
    }
    assert!(!band.is_moving());
    assert_eq!(band.live_alpha(), 1.0);
    assert!(
        max_unblurred_leak < 0.11,
        "peak unblurred leak must stay below 11%, got {max_unblurred_leak}"
    );

    let area = Rect {
        x: 6,
        y: 56,
        width: 788,
        height: 538,
    };
    let t1 = t0 + Duration::from_secs(2);
    band.animate_to(false, Some(empty_departing(area, 1)), t1);
    assert!(band.is_moving());
    assert_eq!(band.departing_alpha(), 1.0);
    assert_eq!(band.live_alpha(), 0.0);

    let mut prev_exit = band.departing_alpha();
    let mut prev_exit_lum = composited_luminance(band.position());
    for step in 1..=60 {
        let now = t1 + Duration::from_millis(step * 16);
        band.step(now);
        let alpha = band.departing_alpha();
        let lum = composited_luminance(band.position());
        assert!(
            alpha <= prev_exit + 1e-6,
            "exit alpha must decrease monotonically: {prev_exit} -> {alpha}"
        );
        assert!(
            lum <= prev_exit_lum + 1e-4 && lum >= 19.9,
            "exit luminance must decrease monotonically without snapping: {prev_exit_lum} -> {lum}"
        );
        prev_exit = alpha;
        prev_exit_lum = lum;
    }
    assert!(!band.is_moving());
    assert_eq!(band.departing_alpha(), 0.0);
    assert!(!band.has_departing());
}

#[test]
fn mid_flight_reversal_continues_smoothly_and_drops_departing_on_reenter() {
    let area = Rect {
        x: 6,
        y: 56,
        width: 788,
        height: 538,
    };
    let t0 = Instant::now();
    let mut band = TopBand::default();
    band.snap(true);
    band.animate_to(false, Some(empty_departing(area, 1)), t0);
    band.step(t0 + Duration::from_millis(120));
    let mid_pos = band.position();
    assert!(mid_pos > 0.1 && mid_pos < 0.9, "mid_pos={mid_pos}");
    assert!(band.has_departing());

    band.animate_to(true, None, t0 + Duration::from_millis(120));
    assert!(!band.has_departing());
    assert!(band.is_moving());
    assert!((band.position() - mid_pos).abs() < 1e-6);
    assert!((band.live_alpha() - TopBand::optical_alpha(mid_pos)).abs() < 1e-6);

    band.step(t0 + Duration::from_secs(2));
    assert!(!band.is_moving());
    assert_eq!(band.live_alpha(), 1.0);
}

#[test]
fn geometry_and_atlas_invalidation_clear_departing_snapshot() {
    let area = Rect {
        x: 6,
        y: 56,
        width: 788,
        height: 538,
    };
    let t0 = Instant::now();
    let mut band = TopBand::default();
    band.snap(true);
    band.animate_to(false, Some(empty_departing(area, 3)), t0);
    assert!(band.has_departing());
    assert_eq!(band.departing_dividers(area), &[(394, 12)]);

    band.invalidate_atlas(3);
    assert!(band.has_departing());
    band.invalidate_atlas(4);
    assert!(!band.has_departing());

    band.snap(true);
    band.animate_to(false, Some(empty_departing(area, 4)), t0);
    band.invalidate_geometry(Some(Rect { width: 900, ..area }));
    assert!(!band.has_departing());
}
