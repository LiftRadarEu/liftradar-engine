//! The alpine map's forest: a tree every few metres wherever the cover says there is forest, off the pistes,
//! lifts and houses, in square plots the engines draw by their distance, each planted when the camera first comes
//! near (a wide resort has millions of trees). The same trees on every visit.

use super::pack::{AlpineLand, Square};
use crate::math::js_round;
use std::f64::consts::PI;
use std::sync::Arc;

/// Metres a side of a plot.
pub const PLOT_M: f64 = 400.0;
/// A tree's bytes: u16 x, z over the near square, y in 0.1 m over the forest's `base`, then its height (high byte,
/// 0.15 m) and a seed.
pub const TREE_BYTES: usize = 8;

/// Less forest than this in a cell grows no tree.
const LEAST: f64 = 0.25;
/// The cells nothing grows in round the lifts and houses.
const CLEAR_CELL_M: f64 = 10.0;

/// The same numbers from the same seed (mulberry32).
struct Random(u32);

impl Random {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b_79f5);
        let s = self.0;
        let mut t = (s ^ (s >> 15)).wrapping_mul(1 | s);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        f64::from(t ^ (t >> 14)) / 4_294_967_296.0
    }
}

/// What is painted on the snow (pistes, roads, villages), over the near square: a bit a pixel, row by row, north first.
#[derive(Clone, Debug, PartialEq)]
pub struct Painted {
    size: usize,
    bits: Vec<u8>,
}

impl Painted {
    pub fn new(size: usize) -> Painted {
        Painted { size, bits: vec![0; (size * size).div_ceil(8)] }
    }

    /// From its bits, the lowest first in each byte; none when they aren't `size` by `size`.
    pub fn from_bits(size: usize, bits: Vec<u8>) -> Option<Painted> {
        (size > 0 && bits.len() == (size * size).div_ceil(8)).then_some(Painted { size, bits })
    }

    /// Pixels a side.
    pub fn size(&self) -> usize {
        self.size
    }

    fn set(&mut self, x: usize, y: usize) {
        let i = y * self.size + x;
        self.bits[i >> 3] |= 1 << (i & 7);
    }

    pub(crate) fn get(&self, x: usize, y: usize) -> bool {
        let i = y * self.size + x;
        self.bits[i >> 3] >> (i & 7) & 1 == 1
    }

    /// The pixels whose middles are between `from` and `to`, of those there are.
    fn span(&self, from: f64, to: f64) -> std::ops::Range<usize> {
        let at = |v: f64| (v - 0.5).ceil().clamp(0.0, self.size as f64) as usize;
        at(from)..at(to).max(at(from))
    }

    /// A line `width` wide, its ends and joins round, in pixels.
    pub fn line(&mut self, points: &[[f64; 2]], width: f64) {
        let reach = width / 2.0;
        for (a, b) in points.iter().zip(points.iter().skip(1)) {
            // In short pieces, so little round each is looked at in vain.
            let pieces = ((b[0] - a[0]).hypot(b[1] - a[1]) / (4.0 * reach).max(8.0)).ceil().max(1.0);
            let along = |k: f64| [a[0] + (b[0] - a[0]) * k / pieces, a[1] + (b[1] - a[1]) * k / pieces];
            for k in 0..pieces as usize {
                let (p, q) = (along(k as f64), along(k as f64 + 1.0));
                let (d, len2) = ([q[0] - p[0], q[1] - p[1]], (q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2));
                for y in self.span(p[1].min(q[1]) - reach, p[1].max(q[1]) + reach) {
                    for x in self.span(p[0].min(q[0]) - reach, p[0].max(q[0]) + reach) {
                        let from = [x as f64 + 0.5 - p[0], y as f64 + 0.5 - p[1]];
                        let t = if len2 > 0.0 { ((from[0] * d[0] + from[1] * d[1]) / len2).clamp(0.0, 1.0) } else { 0.0 };
                        if (from[0] - d[0] * t).hypot(from[1] - d[1] * t) <= reach {
                            self.set(x, y);
                        }
                    }
                }
            }
        }
    }

    /// An area inside its rings, in pixels: an outer one, and any holes in it.
    pub fn area(&mut self, rings: &[Vec<[f64; 2]>]) {
        let (low, high) = rings.iter().flatten().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), p| (l.min(p[1]), h.max(p[1])));
        if low > high {
            return;
        }
        // Each side at the rows it crosses, so a large forest isn't gone through for every row.
        let rows = self.span(low, high);
        let mut crossings: Vec<Vec<f64>> = vec![Vec::new(); rows.len()];
        for ring in rings {
            for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                for y in self.span(a[1].min(b[1]), a[1].max(b[1])) {
                    let middle = y as f64 + 0.5;
                    if (a[1] > middle) != (b[1] > middle) {
                        crossings[y - rows.start].push(a[0] + (b[0] - a[0]) * (middle - a[1]) / (b[1] - a[1]));
                    }
                }
            }
        }
        for (y, mut crossings) in rows.zip(crossings) {
            crossings.sort_by(f64::total_cmp);
            for &[from, to] in crossings.as_chunks::<2>().0 {
                for x in self.span(from, to) {
                    self.set(x, y);
                }
            }
        }
    }
}

/// Where nothing may grow on the near square.
#[derive(Clone, Debug)]
pub struct Kept {
    half_m: f64,
    across: usize,
    clear: Vec<bool>,
    painted: Option<Painted>,
}

impl Kept {
    /// Clear round `points` (x, z: the lifts' ways, the houses), and of what's `painted` on the snow.
    pub fn new(half_m: f64, points: impl IntoIterator<Item = [f64; 2]>, painted: Option<Painted>) -> Kept {
        let across = (2.0 * half_m / CLEAR_CELL_M).ceil() as usize + 1;
        let mut kept = Kept { half_m, across, clear: vec![false; across * across], painted };
        for [x, z] in points {
            for dx in [-CLEAR_CELL_M, 0.0, CLEAR_CELL_M] {
                for dz in [-CLEAR_CELL_M, 0.0, CLEAR_CELL_M] {
                    if let Some(i) = kept.cell(x + dx, z + dz) {
                        kept.clear[i] = true;
                    }
                }
            }
        }
        kept
    }

    fn cell(&self, x: f64, z: f64) -> Option<usize> {
        let at = |v: f64| {
            let i = ((v + self.half_m) / CLEAR_CELL_M).floor();
            (i >= 0.0 && i < self.across as f64).then_some(i as usize)
        };
        Some(at(x)? * self.across + at(z)?)
    }

    pub(super) fn holds(&self, x: f64, z: f64) -> bool {
        self.cell(x, z).is_some_and(|i| self.clear[i])
            || self.painted.as_ref().is_some_and(|p| {
                let at = |v: f64| (((v + self.half_m) / (2.0 * self.half_m) * p.size as f64).floor().max(0.0) as usize).min(p.size - 1);
                p.get(at(x), at(z))
            })
    }
}

/// A plot with any forest on it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plot {
    row: usize,
    col: usize,
    /// On the land.
    pub middle: [f64; 3],
}

#[derive(Clone, Debug)]
pub struct Forest {
    pub plots: Vec<Plot>,
    /// The height the trees' y are over.
    pub base: f64,
    /// How many times larger than planted the trees are drawn: over a ski day, beside its rider, 1 over a resort.
    pub scale: f64,
    half_m: f64,
    near: Arc<Square>,
    kept: Kept,
    /// How much of each cell is forest, `cover_n` by `cover_n`.
    density: Vec<u8>,
    cover_n: usize,
    /// Places a side of a plot.
    per: usize,
    /// A plot's places in a shuffled order, so its first so many are spread over it all.
    order: Vec<u32>,
}

impl Forest {
    pub fn grow(land: &AlpineLand, kept: Kept) -> Forest {
        Forest::grow_scaled(land, kept, 1.0)
    }

    /// `grow`, its trees drawn `scale` times as large; `land`'s tier has them as much further apart.
    pub fn grow_scaled(land: &AlpineLand, kept: Kept, scale: f64) -> Forest {
        let half_m = land.half_m;
        let per = ((PLOT_M / land.tier.tree_step_m).floor() as usize).max(1);
        let mut order: Vec<u32> = (0..(per * per) as u32).collect();
        let mut shuffle = Random(1);
        for i in (1..order.len()).rev() {
            order.swap(i, (shuffle.next() * (i + 1) as f64).floor() as usize);
        }
        let mut forest = Forest {
            plots: Vec::new(),
            base: f64::from(land.near.range().0),
            scale,
            half_m,
            near: Arc::clone(&land.near),
            kept,
            density: land.cover.rgba.as_chunks::<4>().0.iter().map(|p| p[0]).collect(),
            cover_n: land.cover.n,
            per,
            order,
        };
        let cell = forest.cell_m();
        let across = (2.0 * half_m / PLOT_M).ceil() as usize;
        for row in 0..across {
            for col in 0..across {
                let (x0, z0) = (col as f64 * PLOT_M - half_m, row as f64 * PLOT_M - half_m);
                let steps = |from: f64| {
                    let to = half_m.min(from + PLOT_M);
                    std::iter::successors(Some(from), move |v| Some(v + cell)).take_while(move |v| *v <= to)
                };
                if !steps(z0).any(|z| steps(x0).any(|x| forest.density_at(x, z) >= LEAST)) {
                    continue;
                }
                let (x, z) = (x0 + PLOT_M / 2.0, z0 + PLOT_M / 2.0);
                forest.plots.push(Plot { row, col, middle: [x, forest.near.at(half_m, x, z), z] });
            }
        }
        forest
    }

    fn cell_m(&self) -> f64 {
        2.0 * self.half_m / (self.cover_n as f64 - 1.0)
    }

    fn density_at(&self, x: f64, z: f64) -> f64 {
        let cell = self.cell_m();
        let at = |v: f64| (js_round((v + self.half_m) / cell) as usize).min(self.cover_n - 1);
        f64::from(self.density[at(z) * self.cover_n + at(x)]) / 255.0
    }

    /// The trees of plot `k`, TREE_BYTES each as four u16s: evenly thinned if only the first so many are drawn.
    pub fn plant(&self, k: usize) -> Vec<u16> {
        let Some(&Plot { row, col, .. }) = self.plots.get(k) else { return Vec::new() };
        let (half_m, step) = (self.half_m, PLOT_M / self.per as f64);
        let mut random = Random((row * 7919 + col * 104_729 + 17) as u32);
        let mut trees = Vec::new();
        for &k in &self.order {
            let k = k as usize;
            let x = col as f64 * PLOT_M - half_m + ((k % self.per) as f64 + random.next()) * step;
            let z = row as f64 * PLOT_M - half_m + ((k / self.per) as f64 + random.next()) * step;
            let (chance, seed, turn) = (random.next(), random.next(), random.next());
            if x >= half_m || z >= half_m {
                continue;
            }
            let density = self.density_at(x, z);
            if density < LEAST || chance > density * 1.3 || self.kept.holds(x, z) {
                continue;
            }
            let y = self.near.at(half_m, x, z);
            // Smaller at the forest's edge, and towards the treeline.
            let tall = (9.0 + seed * 13.0) * (0.55 + 0.45 * density) * (1.0 - 0.45 * ((y - 1500.0) / 600.0).clamp(0.0, 1.0));
            let across = |v: f64| ((v + half_m) / (2.0 * half_m) * 65535.0) as u16;
            let shape = (js_round(tall / 0.15).min(255.0) as u16) << 8 | (turn * 256.0).floor() as u16;
            trees.extend([across(x), across(z), ((y - self.base) * 10.0) as u16, shape]);
        }
        trees
    }
}

/// A spruce one metre tall: `tiers` cones of `sides`, each vertex x, y, z and its slope outwards.
pub fn spruce(tiers: u32, sides: u32) -> Vec<f32> {
    let mut out = Vec::new();
    for t in 0..tiers {
        let part = f64::from(t) / f64::from(tiers);
        let low = 0.06 + part * 0.82;
        let high = if tiers == 1 { 1.0 } else { (low + 1.55 / (f64::from(tiers) + 0.55)).min(1.0) };
        let wide = 0.21 * (1.0 - part * 0.78);
        for s in 0..sides {
            let turn = |k: u32| (f64::from(k) + f64::from(t) * 0.5) / f64::from(sides) * 2.0 * PI;
            let (a, b) = (turn(s), turn(s + 1));
            let m = (a + b) / 2.0;
            for (x, y, z, n) in [(a.cos() * wide, low, a.sin() * wide, a), (b.cos() * wide, low, b.sin() * wide, b), (0.0, high, 0.0, m)] {
                out.extend([x, y, z, n.cos(), n.sin()].map(|v| v as f32));
            }
        }
    }
    out
}

/// The two spruces: the finer, for close by, and the plain one.
pub const FINE_SPRUCE: (u32, u32) = (4, 7);
pub const PLAIN_SPRUCE: (u32, u32) = (2, 4);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alpine::Quality;
    use crate::alpine::pack::Cover;

    #[test]
    fn trees_stand_on_the_land_in_the_forest_off_what_is_kept_clear_the_same_each_time() {
        let (half_m, n) = (400.0, 81);
        let near = Arc::new(Square { n, heights: (0..n * n).map(|i| 1000.0 + (i % n) as f32).collect() });
        // Forest on the west half.
        let rgba = (0..n * n * 4).map(|i| if i % 4 == 0 && (i / 4) % n < 40 { 255 } else { 0 }).collect();
        let tier = Quality::High.tier();
        let cover = Arc::new(Cover { n, rgba });
        let land =
            AlpineLand { quality: Quality::High, tier, half_m, cut_m: [half_m; 2], fine: Arc::clone(&near), near, cover, round: None };
        // A road across the middle, 40 m wide, and a house.
        let mut painted = Painted::new(400);
        painted.line(&[[0.0, 200.0], [400.0, 200.0]], 20.0);
        let house = [-300.0, -300.0];
        let forest = Forest::grow(&land, Kept::new(half_m, [house], Some(painted)));
        assert_eq!(forest.plots.len(), 2);
        let trees = forest.plant(0);
        assert_eq!(trees, forest.plant(0));
        assert!((trees.len() / 4) as f64 > (PLOT_M / tier.tree_step_m).powi(2) * 0.8);
        for &[x, z, y, _] in trees.as_chunks::<4>().0 {
            let at = |v: u16| f64::from(v) / 65535.0 * 2.0 * half_m - half_m;
            let (x, z) = (at(x), at(z));
            assert!(x < 5.0 && z.abs() > 17.9, "{x} {z}");
            assert!((x - house[0]).abs() > 9.9 || (z - house[1]).abs() > 9.9, "{x} {z}");
            assert!((f64::from(y) / 10.0 + forest.base - land.near.at(half_m, x, z)).abs() < 0.2);
        }
        assert!(forest.plant(99).is_empty());
    }

    #[test]
    fn paints_a_line_as_wide_as_it_is_and_an_area_inside_its_ring() {
        let mut p = Painted::new(20);
        p.line(&[[5.0, 5.0], [15.0, 5.0]], 4.0);
        assert!(p.get(10, 3) && p.get(10, 6) && !p.get(10, 2) && !p.get(10, 7));
        assert!(p.get(3, 4) && !p.get(3, 3), "a round end");
        let mut p = Painted::new(20);
        // An L: nothing in its corner.
        p.area(&[vec![[2.0, 2.0], [6.0, 2.0], [6.0, 14.0], [18.0, 14.0], [18.0, 18.0], [2.0, 18.0]]]);
        assert!(p.get(2, 2) && p.get(17, 17) && !p.get(10, 8) && !p.get(1, 5) && !p.get(6, 5));
        // Off the picture's edges, no panic.
        p.line(&[[-50.0, -50.0], [90.0, 70.0]], 3.0);
        p.area(&[vec![[-5.0, -5.0], [40.0, -5.0], [40.0, 1.0]]]);
        assert!(Painted::from_bits(20, vec![0; 50]).is_some() && Painted::from_bits(20, vec![0; 49]).is_none());
    }

    #[test]
    fn a_spruce_is_a_metre_tall() {
        for (tiers, sides) in [FINE_SPRUCE, PLAIN_SPRUCE] {
            let mesh = spruce(tiers, sides);
            assert_eq!(mesh.len(), (tiers * sides * 3 * 5) as usize);
            let top = mesh.as_chunks::<5>().0.iter().map(|v| v[1]).fold(0.0, f32::max);
            assert!(top > 0.9 && top <= 1.0, "{top}");
        }
    }
}
