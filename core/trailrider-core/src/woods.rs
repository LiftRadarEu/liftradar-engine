//! Where a ski day's forest stands: where the map has it (forest_map.rs), off the cliffs. Without a map (offline, or
//! land nobody has mapped) it is made up as forests grow, the same on every load: over most of the slopes below the treeline, in stands with clearings between, thinning out up the mountain and off the cliffs,
//! and leaving the flat valley floor to the fields. Every world's trees stand by it (props.rs, alpine/day.rs).

use crate::forest_map::ForestMap;
use crate::look::look;
use crate::terrain_look::value_noise;

/// Metres across the stands' largest clearings, and across the smaller ones in them.
const STANDS_M: [f64; 3] = [1100.0, 420.0, 130.0];
const SHARES: [f64; 3] = [0.5, 0.32, 0.18];
/// The noise's own period, in cells: far wider than any land.
const PERIOD: usize = 4096;
/// How far the treeline wanders up and down, and over how far below it the forest thins out.
const WANDER_M: f64 = 260.0;
const THINNING_M: f64 = 260.0;
/// Too steep for trees from here (rise over run) to there.
const STEEP: [f64; 2] = [0.85, 1.25];
/// Flatter than this, over the lowest part of the land, is a field: up to so much of the way to its top, and so far up.
const FLAT: f64 = 0.14;
const VALLEY: f64 = 0.12;
const VALLEY_M: f64 = 160.0;

fn smoothstep(from: f64, to: f64, v: f64) -> f64 {
    let t = ((v - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A ski day's forest: a map's, or made up.
pub struct Woods<'a> {
    map: Option<&'a ForestMap>,
    half_m: f64,
    span: [f64; 2],
}

impl<'a> Woods<'a> {
    /// For the land of `heights`, `half_m` each way from its middle.
    pub fn new(map: Option<&'a ForestMap>, heights: &[f32], half_m: f64) -> Woods<'a> {
        Woods { map, half_m, span: span_of(heights) }
    }

    /// How much of the ground at `x, z` (metres from the land's middle) is forest, 0 to 1: `y` its height, `slope` its
    /// rise over run.
    pub fn at(&self, x: f64, z: f64, y: f64, slope: f64) -> f64 {
        let Some(map) = self.map else { return made_up(x, z, y, slope, self.span) };
        let across = |v: f64| (v + self.half_m) / (2.0 * self.half_m);
        map.at(across(x), across(z)) * (1.0 - smoothstep(STEEP[0], STEEP[1], slope))
    }

    /// `at` over the land of `n` by `n` `heights`, a byte a point, and how many points a side: the map's own, finer than
    /// the heights, or the heights'.
    pub fn cover(&self, heights: &[f32], n: usize) -> (usize, Vec<u8>) {
        let points = self.map.map_or(n, |map| map.n().max(n));
        let step = 2.0 * self.half_m / (n as f64 - 1.0);
        let h = |r: usize, c: usize| f64::from(heights[r * n + c]);
        // Over the points either side, or the one there is at an edge.
        let rise = |a: f64, b: f64, points: usize| (a - b) / (points as f64 * step);
        let slopes: Vec<f64> = (0..n * n)
            .map(|k| {
                let (r, c) = (k / n, k % n);
                let (left, right) = (c.saturating_sub(1), (c + 1).min(n - 1));
                let (up, down) = (r.saturating_sub(1), (r + 1).min(n - 1));
                rise(h(r, right), h(r, left), right - left).hypot(rise(h(down, c), h(up, c), down - up))
            })
            .collect();
        let share = (n as f64 - 1.0) / (points as f64 - 1.0);
        let nearest = |i: usize| (i as f64 * share).round() as usize;
        let place = |i: usize| i as f64 * share * step - self.half_m;
        let cover = (0..points * points)
            .map(|k| {
                let (r, c) = (k / points, k % points);
                let near = nearest(r) * n + nearest(c);
                (self.at(place(c), place(r), f64::from(heights[near]), slopes[near]) * 255.0).round() as u8
            })
            .collect();
        (points, cover)
    }
}

/// How much of the ground at `x, z` would be forest were there no map: `span` the land's lowest and highest heights.
fn made_up(x: f64, z: f64, y: f64, slope: f64, span: [f64; 2]) -> f64 {
    let noise = |cell: f64, seed: u32| value_noise(x / cell + 2000.0, z / cell + 2000.0, PERIOD, seed);
    let stands: f64 = STANDS_M.iter().zip(SHARES).zip(11..).map(|((&cell, share), seed)| noise(cell, seed) * share).sum();
    let treeline = look().pines.treeline_m + (noise(STANDS_M[1], 21) - 0.5) * WANDER_M;
    let below = smoothstep(treeline, treeline - THINNING_M, y);
    if below == 0.0 {
        return 0.0;
    }
    // On land all but flat there is no valley, so no fields: its forest stands everywhere.
    let valley = ((span[1] - span[0]) * VALLEY).min(VALLEY_M);
    let low = if valley < 1.0 { 0.0 } else { 1.0 - smoothstep(valley * 0.5, valley, y - span[0]) };
    let field = (1.0 - smoothstep(FLAT * 0.4, FLAT, slope)) * low;
    smoothstep(0.4, 0.52, stands) * below * (1.0 - smoothstep(STEEP[0], STEEP[1], slope)) * (1.0 - field)
}

/// The lowest and highest of `heights`.
fn span_of(heights: &[f32]) -> [f64; 2] {
    let (low, high) = heights.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), &h| (low.min(h), high.max(h)));
    [low, high].map(f64::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grown(heights: &[f32], n: usize, step: f64) -> Vec<u8> {
        Woods::new(None, heights, (n - 1) as f64 * step / 2.0).cover(heights, n).1
    }

    #[test]
    fn made_up_forest_covers_much_of_the_slopes_below_the_treeline_and_none_above() {
        let (n, step) = (201, 40.0);
        // A slope from 1000 m in the north up to 2800 m in the south.
        let heights: Vec<f32> = (0..n * n).map(|k| 1000.0 + (k / n) as f32 * 9.0).collect();
        let forest = grown(&heights, n, step);
        let share = |rows: std::ops::Range<usize>| {
            let bytes = &forest[rows.start * n..rows.end * n];
            bytes.iter().map(|&b| f64::from(b) / 255.0).sum::<f64>() / bytes.len() as f64
        };
        assert!((0.35..0.9).contains(&share(30..70)), "{}", share(30..70));
        assert_eq!(share(120..n), 0.0);
        assert!(share(80..100) < share(30..70), "thinner by the treeline");
        assert_eq!(forest, grown(&heights, n, step));
    }

    #[test]
    fn no_forest_on_a_cliff_or_the_valley_floor() {
        for x in 0..60 {
            let x = f64::from(x) * 173.0 - 5000.0;
            assert_eq!(made_up(x, 40.0, 1200.0, 1.4, [1000.0, 2800.0]), 0.0);
            assert_eq!(made_up(x, 40.0, 1010.0, 0.02, [1000.0, 2800.0]), 0.0);
        }
    }

    #[test]
    fn low_hills_and_flat_land_have_forest_too() {
        let flat = vec![700.0; 101 * 101];
        assert!(grown(&flat, 101, 40.0).iter().any(|&f| f > 200));
    }

    #[test]
    fn a_map_says_where_the_forest_is_but_for_cliffs() {
        // Forest in the map's west half, however high, and none in its east.
        let map = ForestMap::from_bytes((0..300 * 300).map(|k| if k % 300 < 150 { 255 } else { 0 }).collect()).expect("a map");
        // Gentle in the north, a cliff in the south.
        let n = 101usize;
        let heights: Vec<f32> = (0..n * n).map(|k| 2600.0 + (k / n) as f32 * 4.0 + (k / n).saturating_sub(60) as f32 * 60.0).collect();
        let woods = Woods::new(Some(&map), &heights, 2000.0);
        let (points, cover) = woods.cover(&heights, n);
        assert_eq!(points, 300);
        let at = |r: usize, c: usize| cover[r * points + c];
        assert_eq!([at(60, 60), at(60, 240), at(240, 60)], [255, 0, 0]);
    }
}
