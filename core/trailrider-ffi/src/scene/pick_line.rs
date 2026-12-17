//! A lift or piste picked by its line, as a phone's map of the resort draws it (liftradar's ski tiles, from the
//! same map as the scene): the scene's own that runs along it, marked as a tap on it marks it, and the camera
//! gliding to see it.

use super::route::{Framing, see};
use super::{Picked, PickedKind, ResortFrame, Scene};

/// A place in degrees.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct LatLon {
    pub lat: f64,
    pub lon: f64,
}

/// Along a line, a point this often (metres on the flat), for how much of it runs near another.
const STEP_M: f64 = 10.0;
/// Within this of a line (metres on the flat), a point is on it: a lift's or piste's line on the phone's map and
/// the scene's, drawn from the same map, are a few metres apart at most.
const NEAR_M: f64 = 25.0;
/// The least share of the scene's line that must run along the lines given, for it to be the one they draw: a
/// piste lying a short way along a longer one isn't the longer one.
const ALONG_SHARE: f64 = 0.6;

#[uniffi::export]
impl Scene {
    /// A resort on its own: the lift or piste (`kind`) that runs along `lines` (in degrees, as the phone's map draws
    /// it: a piste's in its pieces), picked as a tap on it picks it (marked, and what the map says of it), and the
    /// camera gliding to see the lines whole above the picture's bottom `covered` (density-independent pixels: what
    /// the phone's card hides); before the first frame, once it's drawn. Of the scene's lines that run along them
    /// (at least ALONG_SHARE of theirs), the one the most of them runs along, and most closely. None, and nothing marked or moved, when
    /// none of its kind does (or on a day).
    pub fn pick_line(&self, kind: PickedKind, lines: Vec<Vec<LatLon>>, covered: f64) -> Option<Picked> {
        let r = self.resort.as_ref()?;
        let given: Vec<Vec<[f64; 2]>> = lines
            .iter()
            .map(|line| line.iter().filter_map(|p| r.on_land(p.lat, p.lon)).collect::<Vec<_>>())
            .filter(|line| !line.is_empty())
            .collect();
        let k = best_along(r, kind, &given)?;
        self.mark(Some((kind, k)));
        let points: Vec<[f64; 3]> = given.iter().flatten().map(|&[x, z]| [x, r.ground(x, z), z]).collect();
        let mut live = self.live();
        if live.first_distance == 0.0 {
            live.see_first = Some((points, covered));
        } else {
            see(&mut live, r, &points, covered, Framing::Picked);
        }
        drop(live);
        Some(match kind {
            PickedKind::Lift => r.lift_picked(k),
            PickedKind::Piste => r.piste_picked(k),
        })
    }
}

/// Of the scene's lifts (or pistes, their lines and areas), the one `given` (lines of `x`, `z` points) runs along
/// most and most closely, of those running along it (ALONG_SHARE of an area's points inside it); none when no one
/// does.
fn best_along(r: &ResortFrame, kind: PickedKind, given: &[Vec<[f64; 2]>]) -> Option<usize> {
    let samples: Vec<[f64; 2]> = given.iter().flat_map(|line| along(line)).collect();
    if samples.is_empty() {
        return None;
    }
    let flat = |line: &[[f64; 3]]| -> Vec<[f64; 2]> { line.iter().map(|p| [p[0], p[2]]).collect() };
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for p in &samples {
        lo = [lo[0].min(p[0]), lo[1].min(p[1])];
        hi = [hi[0].max(p[0]), hi[1].max(p[1])];
    }
    // Only those within NEAR_M of the lines' box can run along them.
    let near_box = |line: &[[f64; 2]]| {
        line.iter().any(|p| p[0] >= lo[0] - NEAR_M && p[0] <= hi[0] + NEAR_M && p[1] >= lo[1] - NEAR_M && p[1] <= hi[1] + NEAR_M)
    };
    // How much of the given runs along a line, and how closely (`nearness`), when the line runs along the given: of
    // two lifts side by side, the one the given lies on.
    let line_score = |line: &[[f64; 2]]| -> Option<f64> {
        if line.is_empty() || !near_box(line) {
            return None;
        }
        let own = along(line);
        let on = own.iter().filter(|&&p| given.iter().any(|g| off(g, p) <= NEAR_M)).count();
        if (on as f64) < ALONG_SHARE * own.len() as f64 {
            return None;
        }
        Some(samples.iter().map(|&p| nearness(off(line, p))).sum())
    };
    let scores: Vec<Option<f64>> = match kind {
        PickedKind::Lift => r.lift_lines.iter().map(|l| line_score(&flat(l))).collect(),
        PickedKind::Piste => r
            .piste_lines
            .iter()
            .zip(&r.piste_rings)
            .map(|(line, ring)| match (line, ring) {
                (Some(line), _) => line_score(&flat(line)),
                (None, Some(ring)) => {
                    let ring = flat(ring);
                    if ring.len() < 3 || !near_box(&ring) {
                        return None;
                    }
                    let inside = samples.iter().filter(|&&p| holds(&ring, p)).count();
                    (inside as f64 >= ALONG_SHARE * samples.len() as f64).then_some(inside as f64)
                }
                (None, None) => None,
            })
            .collect(),
    };
    scores.iter().enumerate().filter_map(|(k, s)| s.map(|s| (k, s))).max_by(|a, b| a.1.total_cmp(&b.1)).map(|(k, _)| k)
}

/// How much a point `d` metres off a line counts as on it: in full on it, none from NEAR_M.
fn nearness(d: f64) -> f64 {
    (1.0 - d / NEAR_M).max(0.0)
}

/// A line's points, and more between them so none is further than STEP_M from the next.
fn along(line: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut out: Vec<[f64; 2]> = line.first().copied().into_iter().collect();
    for w in line.windows(2) {
        let ([ax, az], [bx, bz]) = (w[0], w[1]);
        let steps = ((bx - ax).hypot(bz - az) / STEP_M).ceil().max(1.0) as usize;
        out.extend((1..=steps).map(|i| {
            let t = i as f64 / steps as f64;
            [ax + (bx - ax) * t, az + (bz - az) * t]
        }));
    }
    out
}

/// How far `p` is from a line (metres on the flat): from its one point when it has only one.
fn off(line: &[[f64; 2]], p: [f64; 2]) -> f64 {
    match line {
        [] => f64::INFINITY,
        [one] => (one[0] - p[0]).hypot(one[1] - p[1]),
        _ => line
            .windows(2)
            .map(|w| {
                let ([ax, az], [bx, bz]) = (w[0], w[1]);
                let (dx, dz) = (bx - ax, bz - az);
                let t = (((p[0] - ax) * dx + (p[1] - az) * dz) / (dx * dx + dz * dz).max(1e-9)).clamp(0.0, 1.0);
                (ax + t * dx - p[0]).hypot(az + t * dz - p[1])
            })
            .fold(f64::INFINITY, f64::min),
    }
}

/// Whether `p` is inside a ring of points.
fn holds(ring: &[[f64; 2]], p: [f64; 2]) -> bool {
    let mut inside = false;
    let mut j = ring.len() - 1;
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[j]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            inside = !inside;
        }
        j = i;
    }
    inside
}

#[cfg(test)]
mod tests {
    use super::{along, holds, off};

    #[test]
    fn a_line_is_walked_every_step_and_a_point_is_as_far_as_its_nearest_piece() {
        let line = [[0.0, 0.0], [100.0, 0.0]];
        let points = along(&line);
        assert_eq!(points.len(), 11);
        assert_eq!(points.last(), Some(&[100.0, 0.0]));
        assert!((off(&line, [50.0, 20.0]) - 20.0).abs() < 1e-9);
        assert!((off(&line, [130.0, 40.0]) - 50.0).abs() < 1e-9, "past its end, from the end");
        assert!(off(&[], [0.0, 0.0]).is_infinite());
    }

    #[test]
    fn a_point_is_inside_a_ring_or_not() {
        let square = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        assert!(holds(&square, [5.0, 5.0]));
        assert!(!holds(&square, [15.0, 5.0]));
    }
}
