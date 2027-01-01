//! A ski day on the alpine map: its own land, from the elevation tiles as every day's, with the forest woods.rs grows on
//! it, in place of a resort's terrain pack. Its trees are drawn as large beside the rider as the scene's other models
//! are beside the land, so they are fewer, and further off still trees.

use super::forest::{Forest, Kept, Painted};
use super::pack::{AlpineLand, Cover, Square};
use super::{Quality, Tier};
use crate::forest_map::ForestMap;
use crate::woods::Woods;
use std::sync::Arc;

/// A middling tree's height, metres (forest.rs), and how many of the scene's units (look::cartoon_unit) it is to be.
const TREE_M: f64 = 15.5;
const TREE_UNITS: f64 = 9.0;
/// Trees no larger than this many times life, whatever the land's size: a height is a byte in a tree.
const MOST_SCALE: f64 = 24.0;
/// How much of the land counts as bare ground, whose rock shows on gentler slopes: the elevation tiles are smoother than a
/// survey's, their cliffs less steep.
const BARE: u8 = 200;
/// The land at every point of its grid up to here, at least.
const LOD_M: f64 = 4500.0;
/// Trees stand this many times half the land's side from the camera, at least: as good as all of them from where the
/// wide view shows the day, and they are few enough.
const SEEN: f64 = 6.0;
/// The larger trees stand closer for their size.
const CLOSER: f64 = 0.72;
/// Pixels a side of the picture of what's kept clear of trees.
pub const CLEAR_PX: usize = 2048;
/// Samples further apart than this aren't joined: the day jumped there (a lift with no track, the next run).
const JOINED_M: f64 = 400.0;

/// How many times life size a day's trees are, for its scene's unit `px_m` in metres.
pub fn tree_scale(px_m: f64) -> f64 {
    (px_m * TREE_UNITS / TREE_M).clamp(1.0, MOST_SCALE)
}

/// The land of `n` by `n` heights over a square `half_m` each way, drawn at `quality`, its forest where the `map` has it.
pub fn land(heights: Vec<f32>, n: usize, half_m: f64, px_m: f64, quality: Quality, map: Option<&ForestMap>) -> AlpineLand {
    let step = 2.0 * half_m / (n as f64 - 1.0);
    let scale = tree_scale(px_m);
    let tier = quality.tier();
    let tier = Tier {
        grid: step.round().max(1.0) as u32,
        // Finer light than the grid: the ridges' shadows are the relief.
        light: 2,
        // A day is seen whole, from many kilometres off, at a grid already coarse.
        lod_m: tier.lod_m.max(LOD_M),
        trees_m: (tier.trees_m * scale).max(half_m * SEEN),
        fine_trees_m: tier.fine_trees_m * scale,
        tree_step_m: tier.tree_step_m * scale * CLOSER,
        ..tier
    };
    let (points, forest) = Woods::new(map, &heights, half_m).cover(&heights, n);
    let rgba = forest.into_iter().flat_map(|f| [f, BARE, 0, 0]).collect();
    let near = Arc::new(Square { n, heights });
    AlpineLand {
        quality,
        tier,
        half_m,
        cut_m: [half_m; 2],
        fine: Arc::clone(&near),
        near,
        cover: Arc::new(Cover { n: points, rgba }),
        round: None,
    }
}

/// The forest on it: clear of what's `painted` (the pistes, over CLEAR_PX a side; none where there are none), of the runs
/// (`points`, x, y, z and one more each) and of the lifts (`paths`), by `clearance_m` either way.
///
/// The land's cover loses its forest there too: what's under trees is shaded and painted by it.
pub fn forest(land: &mut AlpineLand, px_m: f64, painted: Option<Painted>, points: &[f32], paths: &[[f64; 3]], clearance_m: f64) -> Forest {
    let mut clear = painted.unwrap_or_else(|| Painted::new(CLEAR_PX));
    let px = clear.size() as f64 / (2.0 * land.half_m);
    let at = |x: f64, z: f64| [(x + land.half_m) * px, (z + land.half_m) * px];
    let runs: Vec<[f64; 2]> = points.as_chunks::<4>().0.iter().map(|p| at(f64::from(p[0]), f64::from(p[2]))).collect();
    let lifts: Vec<[f64; 2]> = paths.iter().map(|p| at(p[0], p[2])).collect();
    for way in [runs, lifts] {
        for joined in way.chunk_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < JOINED_M * px) {
            let lone = [joined[0]; 2];
            clear.line(if joined.len() > 1 { joined } else { &lone }, 2.0 * clearance_m * px);
        }
    }
    let kept = Kept::new(land.half_m, [], Some(clear));
    let cover = Arc::make_mut(&mut land.cover);
    let (n, step) = (cover.n, 2.0 * land.half_m / (cover.n as f64 - 1.0));
    for (k, texel) in cover.rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        if texel[0] > 0 && kept.holds((k % n) as f64 * step - land.half_m, (k / n) as f64 * step - land.half_m) {
            texel[0] = 0;
        }
    }
    Forest::grow_scaled(land, kept, tree_scale(px_m))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_days_forest_keeps_off_its_runs_and_lifts() {
        let (n, half_m, px_m) = (321, 3200.0, 7.0);
        let heights: Vec<f32> = (0..n * n).map(|k| 900.0 + (k / n) as f32 * 3.0).collect();
        let mut land = land(heights, n, half_m, px_m, Quality::Medium, None);
        assert_eq!((land.near.n, land.cover.n, land.tier.grid), (n, n, 20));
        // A run down the middle, and a jump to a lift's lone point.
        let points: Vec<f32> = (0..200).flat_map(|i| [0.0, 0.0, i as f32 * 20.0 - 2000.0, 0.0]).collect();
        let forest = forest(&mut land, px_m, None, &points, &[[1500.0, 0.0, 1500.0]], 60.0);
        assert!((100..220).all(|r| land.cover.rgba[(r * n + n / 2) * 4] == 0), "no forest painted under the run");
        let at = |v: u16| f64::from(v) / 65535.0 * 2.0 * half_m - half_m;
        let trees: Vec<[u16; 4]> = (0..forest.plots.len()).flat_map(|k| forest.plant(k).as_chunks::<4>().0.to_vec()).collect();
        assert!(trees.len() > 2000, "{}", trees.len());
        for [x, z, ..] in trees {
            let (x, z) = (at(x), at(z));
            assert!(x.hypot(z - z.clamp(-2000.0, 1980.0)) > 55.0, "on the run: {x} {z}");
            assert!((x - 1500.0).hypot(z - 1500.0) > 55.0, "at the lift: {x} {z}");
        }
    }

    #[test]
    fn trees_grow_with_the_scenes_unit_but_never_under_life_size() {
        assert_eq!(tree_scale(0.1), 1.0);
        assert!(tree_scale(8.0) > tree_scale(5.0));
        assert_eq!(tree_scale(1e6), MOST_SCALE);
    }
}
