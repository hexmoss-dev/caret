mod stats;

use std::fs;
use std::path::Path;
use stats::{Summary, TrackPoint};

fn parse(input: &str) -> Vec<TrackPoint> {
    input
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(TrackPoint::parse)
        .collect()
}

fn load(path: &Path) -> std::io::Result<Summary> {
    let raw = fs::read_to_string(path)?;
    Ok(stats::summarize(&parse(&raw)))
}

fn main() {
    let path = Path::new("data/ridge.log");
    if let Ok(s) = load(path) {
        println!("{}: +{} m", s.route, s.gain);
    }
}
