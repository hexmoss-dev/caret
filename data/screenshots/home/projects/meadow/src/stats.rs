#[derive(Debug, Clone)]
pub struct TrackPoint {
    pub time: String,
    pub altitude_m: i32,
}

#[derive(Debug, Clone)]
pub struct Summary {
    pub route: String,
    pub samples: usize,
    pub gain: i32,
    pub peak: i32,
}

impl TrackPoint {
    pub fn parse(line: &str) -> Option<Self> {
        let mut parts = line.split_whitespace();
        let time = parts.next()?.to_owned();
        let altitude_m = parts.next()?.parse().ok()?;
        Some(Self { time, altitude_m })
    }
}

pub fn summarize(pts: &[TrackPoint]) -> Summary {
    let mut gain = 0;
    let mut peak = 0;
    for w in pts.windows(2) {
        gain += (w[1].altitude_m - w[0].altitude_m).max(0);
    }
    for p in pts {
        peak = peak.max(p.altitude_m);
    }
    Summary {
        route: "North Ridge".to_owned(),
        samples: pts.len(),
        gain,
        peak,
    }
}
