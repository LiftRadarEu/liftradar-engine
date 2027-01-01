//! What the realistic map knows of the land, worked out once when a day loads (docs/realistic-plan.md,
//! stage 1): a texture over the terrain square, `n` × `n` texels for an `n` × `n` height grid, RGBA8:
//!
//! - r: how open to the sky a spot is (1 open, lower where the land around rises: ambient occlusion),
//!   from the highest horizon in `AO_DIRECTIONS` directions, out to `AO_REACH` doublings of a grid step;
//! - g: how hollow it is close by, b: wider around (0.5 flat, above in a gully, below on a ridge);
//! - a: how dense the forest is, from where the trees stand (each counts for look.json's
//!   `realistic.forest.reachM` around it, `perTree` at its foot, fading to nothing at that reach).
//!
//! Also the detail finer than the grid, one small tile for every day (`detail_texture`).
//!
//! The shader decides snow, rock and forest from these per pixel (web/src/animation/terrainLayer.ts),
//! as its thresholds are still being tuned. Texel (i, j) covers the terrain square's
//! ((i + 0.5) / n, (j + 0.5) / n), as a texture sampled at the land's uv does; the grid's corner points
//! are at its edges. x runs east by column, z south by row, in metres from the square's middle.

use crate::look::look;
use std::f64::consts::PI;
use std::ops::Range;

/// Directions the horizon is looked for in.
pub const AO_DIRECTIONS: usize = 8;
/// Distances along each, doubling from one grid step.
pub const AO_REACH: usize = 7;
/// No place looked at beside a texel is further than this many cells from it.
const REACH_CELLS: usize = (1 << (AO_REACH - 1)) + 2;
/// The hollow close by is measured this many grid steps either way, the wider one this many.
const NEAR_STEPS: f64 = 2.0;
const FAR_STEPS: f64 = 6.0;
/// How strongly a hollow's depth (as a slope over its reach) moves g and b off 0.5.
const HOLLOW_GAIN: f64 = 1.5;

/// How the realistic map spreads its forest (look.json's `realistic.forest`).
#[derive(Clone, Copy, Debug, PartialEq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForestLook {
    pub reach_m: f64,
    pub per_tree: f64,
}

/// The texture for a grid of `n` × `n` `heights` (row by row, as HeightGrid holds them) over a square
/// `size_m` metres a side, with trees standing at `trees` (x, z metres from the square's middle), each making forest of
/// the ground as far as `reach_m` round it (the realistic map's own reach if none).
pub fn terrain_look(heights: &[f32], n: usize, size_m: f64, trees: &[[f64; 2]], reach_m: Option<f64>) -> Vec<u8> {
    let mut looking = Looking::new(n, size_m, trees, reach_m);
    looking.rows(heights, n);
    looking.out
}

/// `terrain_look` some rows at a time: over a wide resort's fine grid it's seconds of work on a phone, which a web page
/// does between its frames.
pub struct Looking {
    n: usize,
    step: f64,
    /// The next row, the one it ends before, and the columns it does.
    row: usize,
    last: usize,
    cols: Range<usize>,
    /// The texture so far.
    pub out: Vec<u8>,
    /// Where the horizon is looked for round a texel, AO_REACH in each direction, then the hollows' four and four.
    around: Vec<Aside>,
    here: Aside,
    // A row's, kept from one to the next: the heights along it, the horizon so far, and what's hidden of the sky.
    line: Vec<f64>,
    found: Vec<f64>,
    best: Vec<f64>,
    hidden: Vec<f64>,
}

/// The heights this far off every texel: where between the grid's columns each texel of a row reads.
struct Aside {
    /// Grid steps south.
    dz: f64,
    /// The column west of the place, clamped to the grid as the shader clamps it, the one east, and the share of that.
    columns: Vec<(u32, u32, f64)>,
}

impl Aside {
    fn new(n: usize, dx: f64, dz: f64) -> Aside {
        let top = n as i64 - 1;
        let columns = (0..n)
            .map(|i| {
                let fx = (i as f64 + 0.5) * grid_units(n) + dx;
                let c = fx.floor();
                ((c as i64).clamp(0, top) as u32, (c as i64 + 1).clamp(0, top) as u32, fx - c)
            })
            .collect();
        Aside { dz, columns }
    }

    /// The heights beside each texel of row `j` in `cols`, bilinear, into `out`; `line` is room to work in.
    fn read(&self, heights: &[f32], n: usize, j: usize, cols: &Range<usize>, line: &mut [f64], out: &mut [f64]) {
        let top = n as i64 - 1;
        let fz = (j as f64 + 0.5) * grid_units(n) + self.dz;
        let r = fz.floor();
        let t = fz - r;
        // As far either side as any place beside a texel is.
        let wide = cols.start.saturating_sub(REACH_CELLS)..n.min(cols.end + REACH_CELLS);
        let row = |r: i64| &heights[r.clamp(0, top) as usize * n..][wide.clone()];
        for ((to, &a), &b) in line[wide.clone()].iter_mut().zip(row(r as i64)).zip(row(r as i64 + 1)) {
            *to = f64::from(a) * (1.0 - t) + f64::from(b) * t;
        }
        for (to, &(west, east, t)) in out.iter_mut().zip(&self.columns[cols.clone()]) {
            *to = line[west as usize] * (1.0 - t) + line[east as usize] * t;
        }
    }
}

/// Texel centres to grid units.
fn grid_units(n: usize) -> f64 {
    (n - 1) as f64 / n as f64
}

impl Looking {
    /// The forest is there from the start; `rows` does the rest. The arguments are `terrain_look`'s.
    pub fn new(n: usize, size_m: f64, trees: &[[f64; 2]], reach_m: Option<f64>) -> Looking {
        let mut around = Vec::new();
        for i in 0..AO_DIRECTIONS {
            let a = (i as f64 + 0.37) * (2.0 * PI / AO_DIRECTIONS as f64);
            for k in 0..AO_REACH {
                let r = f64::from(1u32 << k);
                around.push(Aside::new(n, a.cos() * r, a.sin() * r));
            }
        }
        for k in [NEAR_STEPS, FAR_STEPS] {
            around.extend([[k, 0.0], [-k, 0.0], [0.0, k], [0.0, -k]].map(|[dx, dz]| Aside::new(n, dx, dz)));
        }
        let forest = look().realistic.forest;
        let forest = ForestLook { reach_m: reach_m.unwrap_or(forest.reach_m), ..forest };
        let mut out = vec![0u8; n * n * 4];
        if !trees.is_empty() {
            for (texel, density) in out.as_chunks_mut::<4>().0.iter_mut().zip(forest_density(n, size_m, trees, forest)) {
                texel[3] = unit_byte(density);
            }
        }
        let room = || vec![0.0; n];
        Looking {
            n,
            step: size_m / (n - 1) as f64,
            row: 0,
            last: n,
            cols: 0..n,
            out,
            around,
            here: Aside::new(n, 0.0, 0.0),
            line: room(),
            found: room(),
            best: room(),
            hidden: room(),
        }
    }

    /// Only so much of the square, for land cut out as a rectangle: half of it each way, in metres, east and south. To be
    /// said before any `rows`.
    pub fn within(mut self, cut_m: [f64; 2]) -> Looking {
        let n = self.n;
        let half = self.step * (n as f64 - 1.0) / 2.0;
        let [cols, rows] = cut_m.map(|cut| {
            let out = ((half - cut) / (2.0 * half) * n as f64 - 2.0).floor().clamp(0.0, (n / 2) as f64) as usize;
            out..n - out
        });
        (self.row, self.last) = (rows.start, rows.end);
        for room in [&mut self.found, &mut self.best, &mut self.hidden] {
            room.truncate(cols.len());
        }
        self.cols = cols;
        self
    }

    /// Works out the next `count` rows from the heights, the same each time; whether that was the last.
    pub fn rows(&mut self, heights: &[f32], count: usize) -> bool {
        let n = self.n;
        assert_eq!(heights.len(), n * n, "an n x n grid");
        let cols = self.cols.clone();
        let mut h0 = vec![0.0; cols.len()];
        let last = self.row.saturating_add(count).min(self.last);
        for j in self.row..last {
            self.here.read(heights, n, j, &cols, &mut self.line, &mut h0);
            self.hidden.fill(0.0);
            let (horizon, hollows) = self.around.split_at(AO_DIRECTIONS * AO_REACH);
            for direction in horizon.chunks(AO_REACH) {
                self.best.fill(0.0);
                for (k, aside) in direction.iter().enumerate() {
                    aside.read(heights, n, j, &cols, &mut self.line, &mut self.found);
                    let away = f64::from(1u32 << k) * self.step;
                    for ((best, h), h0) in self.best.iter_mut().zip(&self.found).zip(&h0) {
                        let slope = (h - h0) / away;
                        if slope > *best {
                            *best = slope;
                        }
                    }
                }
                for (hidden, best) in self.hidden.iter_mut().zip(&self.best) {
                    *hidden += best / (1.0 + best * best).sqrt();
                }
            }
            let texels = self.out[(j * n + cols.start) * 4..][..cols.len() * 4].as_chunks_mut::<4>().0;
            for (texel, hidden) in texels.iter_mut().zip(&self.hidden) {
                texel[0] = unit_byte(1.0 - hidden / AO_DIRECTIONS as f64);
            }
            for (c, (four, steps)) in hollows.chunks(4).zip([NEAR_STEPS, FAR_STEPS]).enumerate() {
                let sum = &mut self.hidden;
                sum.fill(0.0);
                for aside in four {
                    aside.read(heights, n, j, &cols, &mut self.line, &mut self.found);
                    sum.iter_mut().zip(&self.found).for_each(|(sum, h)| *sum += h);
                }
                for ((texel, sum), h0) in texels.iter_mut().zip(sum.iter()).zip(&h0) {
                    texel[1 + c] = unit_byte(0.5 + (sum * 0.25 - h0) / (steps * self.step) * HOLLOW_GAIN);
                }
            }
        }
        self.row = last;
        last == self.last
    }
}

/// The forest's density per texel, 0 to 1.
fn forest_density(n: usize, size_m: f64, trees: &[[f64; 2]], forest: ForestLook) -> Vec<f64> {
    let mut density = vec![0.0; n * n];
    let texel_m = size_m / n as f64;
    let reach = forest.reach_m / texel_m; // in texels
    for &[x, z] in trees {
        // The tree's place in texels, where texel i's centre is at i + 0.5.
        let (tx, tz) = ((x + size_m / 2.0) / texel_m, (z + size_m / 2.0) / texel_m);
        let (i0, i1) = (((tx - reach).floor().max(0.0)) as usize, ((tx + reach).ceil().min(n as f64)) as usize);
        let (j0, j1) = (((tz - reach).floor().max(0.0)) as usize, ((tz + reach).ceil().min(n as f64)) as usize);
        for j in j0..j1 {
            for i in i0..i1 {
                let d = ((i as f64 + 0.5 - tx).powi(2) + (j as f64 + 0.5 - tz).powi(2)).sqrt();
                if d < reach {
                    density[j * n + i] += forest.per_tree * (1.0 - d / reach);
                }
            }
        }
    }
    density
}

/// The detail texture's side, in texels; it repeats seamlessly.
pub const DETAIL_SIZE: usize = 256;
/// Lattice cells of its coarsest noise across it: the shaders take one cell for a set number of
/// metres (web/src/animation/terrainLayer.ts).
pub const DETAIL_CELLS: usize = 32;
/// How strongly the noise's slope moves g and b off 0.5, per cell.
pub const DETAIL_SLOPE_GAIN: f64 = 0.25;

/// The realistic map's detail finer than the height grid, the same on every platform, so no shader
/// hashes its own noise (cheaper on a phone's GPU, and the same in every engine): DETAIL_SIZE ×
/// DETAIL_SIZE RGBA8, repeating, where
///
/// - r is smooth noise in three octaves (DETAIL_CELLS cells across, then twice and four times as
///   fine), about 0 to 1;
/// - g and b are its slope east and south, per cell, 0.5 + slope × DETAIL_SLOPE_GAIN (for small
///   relief: wind ripples, rock ribs);
/// - a is white noise, a new value every texel (for sparkle, and where poles stand).
pub fn detail_texture() -> Vec<u8> {
    let n = DETAIL_SIZE;
    let per_cell = (n / DETAIL_CELLS) as f64; // texels per coarsest cell
    let fbm: Vec<f64> = (0..n * n)
        .map(|k| {
            let (x, y) = ((k % n) as f64 / per_cell, (k / n) as f64 / per_cell);
            0.55 * value_noise(x, y, DETAIL_CELLS, 0)
                + 0.3 * value_noise(x * 2.0, y * 2.0, DETAIL_CELLS * 2, 1)
                + 0.15 * value_noise(x * 4.0, y * 4.0, DETAIL_CELLS * 4, 2)
        })
        .collect();
    let at = |i: usize, j: usize| fbm[(j % n) * n + (i % n)];
    let mut out = vec![0u8; n * n * 4];
    for j in 0..n {
        for i in 0..n {
            let o = (j * n + i) * 4;
            // Central differences, wrapping round the tile, per cell.
            let east = (at(i + 1, j) - at(i + n - 1, j)) / 2.0 * per_cell;
            let south = (at(i, j + 1) - at(i, j + n - 1)) / 2.0 * per_cell;
            out[o] = unit_byte(at(i, j));
            out[o + 1] = unit_byte(0.5 + east * DETAIL_SLOPE_GAIN);
            out[o + 2] = unit_byte(0.5 + south * DETAIL_SLOPE_GAIN);
            out[o + 3] = (hash(i as u32, j as u32, 7) >> 24) as u8;
        }
    }
    out
}

/// Smooth value noise at (x, y) in lattice cells, repeating every `period` cells.
pub(crate) fn value_noise(x: f64, y: f64, period: usize, seed: u32) -> f64 {
    let (ix, iy) = (x.floor(), y.floor());
    let (fx, fy) = (x - ix, y - iy);
    let (ux, uy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let p = period as i64;
    let corner = |dx: i64, dy: i64| {
        let (cx, cy) = ((ix as i64 + dx).rem_euclid(p), (iy as i64 + dy).rem_euclid(p));
        f64::from(hash(cx as u32, cy as u32, seed)) / f64::from(u32::MAX)
    };
    let top = corner(0, 0) * (1.0 - ux) + corner(1, 0) * ux;
    let bottom = corner(0, 1) * (1.0 - ux) + corner(1, 1) * ux;
    top * (1.0 - uy) + bottom * uy
}

/// An integer hash of a lattice point (PCG's output step over a mix of the three), so the noise is
/// the same on every platform, with no floating point in it.
fn hash(x: u32, y: u32, seed: u32) -> u32 {
    let mut v = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77) ^ seed.wrapping_mul(0xC2B2_AE3D);
    v = v.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
    let word = ((v >> ((v >> 28) + 4)) ^ v).wrapping_mul(277_803_737);
    (word >> 22) ^ word
}

/// 0 to 1 as a byte, rounded, clamped.
fn unit_byte(v: f64) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    const N: usize = 33;

    fn texel(t: &[u8], i: usize, j: usize) -> [u8; 4] {
        let o = (j * N + i) * 4;
        [t[o], t[o + 1], t[o + 2], t[o + 3]]
    }

    #[test]
    fn the_detail_repeats_and_its_slope_follows_its_noise() {
        let t = detail_texture();
        let n = DETAIL_SIZE;
        let px = |i: usize, j: usize, c: usize| f64::from(t[((j % n) * n + (i % n)) * 4 + c]);
        // Across the seam the noise goes on as smoothly as anywhere else.
        let seam = (0..n).map(|j| (px(0, j, 0) - px(n - 1, j, 0)).abs()).fold(0.0, f64::max);
        let inside = (0..n).map(|j| (px(100, j, 0) - px(99, j, 0)).abs()).fold(0.0, f64::max);
        assert!(seam <= inside + 2.0, "seam {seam}, inside {inside}");
        // Where the noise rises east, g is above the middle.
        let (i, j) = (0..n * n).map(|k| (k % n, k / n)).max_by_key(|&(i, j)| (px(i + 1, j, 0) - px(i + n - 1, j, 0)) as i64).unwrap();
        assert!(px(i, j, 1) > 140.0, "g {}", px(i, j, 1));
        // The white noise covers the bytes evenly enough.
        let high = (0..n * n).filter(|&k| t[k * 4 + 3] >= 247).count() as f64 / (n * n) as f64;
        assert!((0.02..0.045).contains(&high), "{high}");
    }

    #[test]
    fn flat_land_is_open_and_level() {
        let t = terrain_look(&vec![1000.0; N * N], N, 640.0, &[], None);
        assert_eq!(texel(&t, 16, 16), [255, 128, 128, 0]);
    }

    #[test]
    fn a_valley_floor_is_hollow_and_shut_in_and_a_ridge_is_not() {
        // A valley running north-south: the land rises east and west of the middle column.
        let valley: Vec<f32> = (0..N * N).map(|k| ((k % N) as f32 - 16.0).abs() * 15.0).collect();
        let t = terrain_look(&valley, N, 640.0, &[], None);
        let floor = texel(&t, 16, 16);
        assert!(floor[0] < 200, "the floor sees less sky: {floor:?}");
        assert!(floor[1] > 128 && floor[2] > 128, "the floor is hollow: {floor:?}");
        let ridge: Vec<f32> = valley.iter().map(|h| 300.0 - h).collect();
        let top = texel(&terrain_look(&ridge, N, 640.0, &[], None), 16, 16);
        assert_eq!(top[0], 255, "a ridge sees the whole sky");
        assert!(top[1] < 128 && top[2] < 128, "a ridge is not hollow: {top:?}");
    }

    #[test]
    fn a_few_rows_at_a_time_come_to_the_same() {
        let land: Vec<f32> = (0..N * N).map(|k| ((k * 7919) % 613) as f32).collect();
        let trees = [[30.0, -50.0]];
        let mut looking = Looking::new(N, 640.0, &trees, None);
        while !looking.rows(&land, 5) {}
        assert!(looking.out == terrain_look(&land, N, 640.0, &trees, None));
    }

    #[test]
    fn a_rectangle_of_it_is_the_same_there() {
        let land: Vec<f32> = (0..N * N).map(|k| ((k * 7919) % 613) as f32).collect();
        let (size, cut) = (640.0, [300.0, 90.0]);
        let whole = terrain_look(&land, N, size, &[], None);
        let mut looking = Looking::new(N, size, &[], None).within(cut);
        while !looking.rows(&land, 5) {}
        let at = |i: usize| ((i as f64 + 0.5) / N as f64 - 0.5) * size;
        for k in 0..N * N {
            if at(k % N).abs() < cut[0] && at(k / N).abs() < cut[1] {
                assert_eq!(looking.out[k * 4..][..4], whole[k * 4..][..4]);
            }
        }
        assert_eq!(looking.out[..4], [0; 4], "nothing worked out at the corner");
    }

    #[test]
    fn the_forest_is_densest_at_a_tree_and_gone_past_its_reach() {
        let forest = look().realistic.forest;
        let t = terrain_look(&vec![0.0; N * N], N, 640.0, &[[0.0, 0.0]], None);
        let at_foot = texel(&t, 16, 16)[3];
        assert!(f64::from(at_foot) > forest.per_tree * 255.0 * 0.9, "{at_foot}");
        let texel_m = 640.0 / N as f64;
        let past = ((forest.reach_m / texel_m).ceil() as usize + 1).min(16);
        assert_eq!(texel(&t, 16 + past, 16)[3], 0);
    }
}
