//! What of the alpine map a camera sees: the land's pieces, each in the detail its distance needs, and the forest's
//! plots, thinned with distance.

use super::Tier;
use super::forest::{Forest, PLOT_M};
use super::pack::{AlpineLand, Square};

/// Cells a side of a piece of land.
pub const CHUNK: usize = 64;
/// Points a side of one; a piece's points are numbered row by row, then again for its skirt.
pub const SIDE: usize = CHUNK + 1;
/// Every how many points a piece is drawn at.
pub const STRIDES: [usize; 5] = [1, 2, 4, 8, 16];

/// The planes round what a view-projection matrix (column by column, depth 0 to 1) shows.
#[derive(Clone, Debug)]
pub struct Frustum([[f64; 4]; 6]);

impl Frustum {
    pub fn new(m: &[f64; 16]) -> Frustum {
        let row = |r: usize| [m[r], m[4 + r], m[8 + r], m[12 + r]];
        let (x, y, z, w) = (row(0), row(1), row(2), row(3));
        let plane = |a: [f64; 4], sign: f64, from: [f64; 4]| {
            let p: [f64; 4] = std::array::from_fn(|i| from[i] + sign * a[i]);
            let l = length([p[0], p[1], p[2]]);
            p.map(|v| if l == 0.0 { v } else { v / l })
        };
        Frustum([plane(x, 1.0, w), plane(x, -1.0, w), plane(y, 1.0, w), plane(y, -1.0, w), plane(z, 1.0, [0.0; 4]), plane(z, -1.0, w)])
    }

    /// Whether any of a ball may be seen.
    pub fn sees(&self, c: [f64; 3], r: f64) -> bool {
        self.0.iter().all(|p| p[0] * c[0] + p[1] * c[1] + p[2] * c[2] + p[3] > -r)
    }
}

fn length([x, y, z]: [f64; 3]) -> f64 {
    (x * x + y * y + z * z).sqrt()
}

fn away(a: [f64; 3], b: [f64; 3]) -> f64 {
    length([a[0] - b[0], a[1] - b[1], a[2] - b[2]])
}

/// A piece of the land from point `col`, `row`, in a ball.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    pub col: usize,
    pub row: usize,
    pub middle: [f64; 3],
    pub radius: f64,
}

/// A square cut in pieces; those wholly outside `cut` (half of it each way, east and south) left out, and those wholly
/// inside `hole` metres of the middle.
pub fn pieces(Square { n, heights }: &Square, half: f64, cut: [f64; 2], hole: f64) -> Vec<Piece> {
    let n = *n;
    let step = (2.0 * half) / (n as f64 - 1.0);
    let mut out = Vec::new();
    for row in (0..n - 1).step_by(CHUNK) {
        for col in (0..n - 1).step_by(CHUNK) {
            let (x0, z0) = (col as f64 * step - half, row as f64 * step - half);
            let (x1, z1) = (half.min(x0 + CHUNK as f64 * step), half.min(z0 + CHUNK as f64 * step));
            let outside = x0.max(-x1) >= cut[0] || z0.max(-z1) >= cut[1];
            if outside || (-x0).max(x1).max(-z0).max(z1) < hole {
                continue;
            }
            let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
            for r in (row..=(n - 1).min(row + CHUNK)).step_by(2) {
                for c in (col..=(n - 1).min(col + CHUNK)).step_by(2) {
                    let h = f64::from(heights[r * n + c]);
                    low = low.min(h);
                    high = high.max(h);
                }
            }
            let middle = [(x0 + x1) / 2.0, (low + high) / 2.0, (z0 + z1) / 2.0];
            out.push(Piece { col, row, middle, radius: length([x1 - x0, high - low, z1 - z0]) / 2.0 });
        }
    }
    out
}

/// A piece's triangles at every `stride`-th point, with its skirt, which hides the gaps where pieces of different
/// detail meet.
pub fn piece_indices(stride: usize) -> Vec<u16> {
    let at = |r: usize, c: usize| (r * SIDE + c) as u16;
    let under = (SIDE * SIDE) as u16;
    let mut out = Vec::new();
    for r in (0..CHUNK).step_by(stride) {
        for c in (0..CHUNK).step_by(stride) {
            let (a, b, d, e) = (at(r, c), at(r, c + stride), at(r + stride, c), at(r + stride, c + stride));
            out.extend([a, b, d, d, b, e]);
        }
    }
    for k in (0..CHUNK).step_by(stride) {
        for (a, b) in [
            (at(0, k), at(0, k + stride)),
            (at(CHUNK, k), at(CHUNK, k + stride)),
            (at(k, 0), at(k + stride, 0)),
            (at(k, CHUNK), at(k + stride, CHUNK)),
        ] {
            out.extend([a, b, a + under, a + under, b, b + under]);
        }
    }
    out
}

/// The pieces to draw of a square, the finest first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PiecesSeen {
    /// Each piece's first point (column, row), how far its skirt hangs, metres, and 0.
    pub instances: Vec<f32>,
    /// How many of them are drawn at each of `STRIDES`, one after the other.
    pub counts: [u32; STRIDES.len()],
}

/// A plot to draw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlotSeen {
    /// Which of the forest's plots.
    pub plot: usize,
    /// As the finer spruce.
    pub fine: bool,
    /// How much of its trees, the first of them.
    pub share: f64,
}

impl PlotSeen {
    /// How many of its `planted` trees that is.
    pub fn of(&self, planted: usize) -> usize {
        (planted as f64 * self.share).ceil() as usize
    }
}

struct Ground {
    pieces: Vec<Piece>,
    step: f64,
}

/// The land cut up for drawing.
pub struct LandView {
    tier: Tier,
    near: Ground,
    far: Option<Ground>,
}

/// What a camera sees of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    pub near: PiecesSeen,
    pub far: PiecesSeen,
    /// The nearest first.
    pub plots: Vec<PlotSeen>,
}

impl LandView {
    pub fn new(land: &AlpineLand) -> LandView {
        let ground = |square: &Square, half: f64, cut: [f64; 2], hole: f64| Ground {
            pieces: pieces(square, half, cut, hole),
            step: (2.0 * half) / (square.n as f64 - 1.0),
        };
        LandView {
            tier: land.tier,
            near: ground(&land.near, land.half_m, land.cut_m, 0.0),
            far: land.round.as_ref().map(|r| ground(&r.heights, r.half_m, [r.half_m; 2], land.half_m)),
        }
    }

    /// How far from the camera trees stand, with `detail` of the tier's drawn.
    pub fn trees_m(&self, detail: f64) -> f64 {
        self.tier.trees_m * detail
    }

    /// What a camera at `eye` sees through `view_proj` (column by column, depth 0 to 1), with `detail` of the tier's
    /// drawn, 1 all of it: less brings the trees and the finest land closer in.
    pub fn seen(&self, forest: &Forest, view_proj: &[f64; 16], eye: [f64; 3], detail: f64) -> Seen {
        let frustum = Frustum::new(view_proj);
        let near = self.pieces_seen(&self.near, &frustum, eye, detail);
        let far = self.far.as_ref().map(|far| self.pieces_seen(far, &frustum, eye, detail)).unwrap_or_default();
        Seen { near, far, plots: self.plots_seen(forest, &frustum, eye, detail) }
    }

    fn pieces_seen(&self, ground: &Ground, frustum: &Frustum, eye: [f64; 3], detail: f64) -> PiecesSeen {
        // The far land is as many times coarser as its step is longer.
        let lod_m = self.tier.lod_m * detail * (ground.step / f64::from(self.tier.grid));
        let mut lists: [Vec<&Piece>; STRIDES.len()] = Default::default();
        for piece in ground.pieces.iter().filter(|p| frustum.sees(p.middle, p.radius)) {
            let away = (away(piece.middle, eye) - piece.radius).max(1.0);
            let k = (away / lod_m).log2().ceil().clamp(0.0, (STRIDES.len() - 1) as f64) as usize;
            lists[k].push(piece);
        }
        let mut out = PiecesSeen::default();
        for (k, list) in lists.iter().enumerate() {
            out.counts[k] = list.len() as u32;
            let skirt = (ground.step * STRIDES[k] as f64 * 1.5) as f32;
            out.instances.extend(list.iter().flat_map(|p| [p.col as f32, p.row as f32, skirt, 0.0]));
        }
        out
    }

    fn plots_seen(&self, forest: &Forest, frustum: &Frustum, eye: [f64; 3], detail: f64) -> Vec<PlotSeen> {
        let trees_m = self.trees_m(detail);
        let mut near: Vec<(usize, f64)> = forest
            .plots
            .iter()
            .enumerate()
            .map(|(k, plot)| (k, away(plot.middle, eye)))
            .filter(|&(k, away)| away - PLOT_M < trees_m && frustum.sees(forest.plots[k].middle, PLOT_M))
            .collect();
        near.sort_by(|a, b| a.1.total_cmp(&b.1));
        near.into_iter()
            .map(|(plot, away)| PlotSeen {
                plot,
                fine: away - PLOT_M * 0.7 < self.tier.fine_trees_m * detail,
                // Thinned with distance, never under two in five.
                share: (1.35 - away / trees_m).clamp(0.4, 1.0),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::{View, view_projection};
    use std::f64::consts::PI;

    fn flat(n: usize) -> Square {
        Square { n, heights: vec![0.0; n * n] }
    }

    #[test]
    fn sees_what_is_in_front_of_the_camera() {
        // 100 m north of the middle, looking at it, level.
        let view = View { target: [0.0; 3], distance: 100.0, yaw: PI, pitch: 0.0 };
        let f = Frustum::new(&view_projection(&view, 1.0));
        assert!(f.sees([0.0; 3], 1.0));
        assert!(!f.sees([0.0, 0.0, -150.0], 1.0), "behind it");
        assert!(!f.sees([200.0, 0.0, 0.0], 1.0) && f.sees([200.0, 0.0, 0.0], 190.0), "to the side");
    }

    #[test]
    fn the_pieces_cover_the_square_once_the_nearest_the_finest() {
        let land = flat(201);
        let all = pieces(&land, 1000.0, [1000.0; 2], 0.0);
        assert_eq!(all.len(), 16);
        assert_eq!(pieces(&land, 1000.0, [1000.0; 2], 700.0).len(), 15, "a hole in the middle, as big as one");
        let strip = pieces(&land, 1000.0, [1000.0, 300.0], 0.0);
        assert!(strip.len() == 8 && strip.iter().all(|p| p.row == 64 || p.row == 128), "the rows a strip is in: {strip:?}");
        let tier = crate::alpine::Quality::Low.tier();
        let view = LandView { tier: Tier { lod_m: 300.0, ..tier }, near: Ground { pieces: all, step: 20.0 }, far: None };
        let camera = View { target: [0.0; 3], distance: 3000.0, yaw: 0.0, pitch: 1.2 };
        let eye = [0.0, 3000.0 * 1.2f64.sin(), 3000.0 * 1.2f64.cos()];
        let seen = view.pieces_seen(&view.near, &Frustum::new(&view_projection(&camera, 1.0)), eye, 1.0);
        assert_eq!(seen.counts.iter().sum::<u32>(), 16);
        assert_eq!(seen.instances.len(), 64);
        assert_eq!(seen.counts[0], 0, "none is near: {:?}", seen.counts);
        assert!(seen.instances[2] >= 60.0, "a coarse piece's skirt hangs lower");
    }

    #[test]
    fn a_pieces_triangles_are_its_cells_and_its_skirt() {
        for stride in STRIDES {
            let cells = CHUNK / stride;
            let list = piece_indices(stride);
            assert_eq!(list.len(), cells * cells * 6 + cells * 4 * 6);
            assert!(list.iter().all(|&i| usize::from(i) < 2 * SIDE * SIDE));
        }
    }
}
