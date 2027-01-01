//! The alpine map (core/trailrider-core/src/alpine): web/src/animation/alpineLand.ts, alpineTrees.ts and
//! alpineLayer.ts. The page fetches a pack's files; this reads them, plants the forest and says what a camera sees.

use crate::boundary::to_json;
use trailrider_core::alpine::forest::{self, Kept, Painted};
use trailrider_core::alpine::pack::{self, Slopes};
use trailrider_core::alpine::{Quality, day, view};
use trailrider_core::forest_map::ForestMap;
use trailrider_core::look::look;
use wasm_bindgen::prelude::*;

fn quality(name: &str) -> Result<Quality, JsError> {
    Quality::from_name(name).ok_or_else(|| JsError::new(&format!("no quality {name}")))
}

/// What a quality (`high`, `medium`, `low`) loads and draws, as JSON (alpine::Tier).
#[wasm_bindgen(js_name = alpineTier)]
pub fn alpine_tier(name: &str) -> Result<String, JsError> {
    Ok(to_json(&quality(name)?.tier()))
}

/// A guess for a device from what the browser says of it (Quality::guess).
#[wasm_bindgen(js_name = guessAlpineQuality)]
pub fn guess_alpine_quality(memory_gb: Option<f64>, cores: Option<u32>, touch: bool, apple: bool) -> String {
    Quality::guess(memory_gb, cores, touch, apple).name().to_owned()
}

/// The next quality down; none under the lowest.
#[wasm_bindgen(js_name = alpineQualityBelow)]
pub fn alpine_quality_below(name: &str) -> Result<Option<String>, JsError> {
    Ok(quality(name)?.below().map(|q| q.name().to_owned()))
}

/// A pack being loaded (alpine::pack::Pack). `land` ends it; free it if it never gets there.
#[wasm_bindgen]
pub struct AlpinePack {
    pack: pack::Pack,
}

#[wasm_bindgen]
impl AlpinePack {
    /// The pack whose meta.json this is, at a quality; undefined when it isn't one this reads.
    pub fn read(meta: &str, name: &str) -> Result<Option<AlpinePack>, JsError> {
        Ok(pack::Pack::read(meta, quality(name)?).map(|pack| AlpinePack { pack }))
    }

    /// The names of the files it wants, beside its meta.json.
    pub fn files(&self) -> Vec<String> {
        self.pack.files().iter().map(|f| f.file.clone()).collect()
    }

    /// What they all take to download.
    #[wasm_bindgen(getter)]
    pub fn bytes(&self) -> f64 {
        self.pack.bytes() as f64
    }

    #[wasm_bindgen(getter, js_name = marginM)]
    pub fn margin_m(&self) -> f64 {
        self.pack.margin_m()
    }

    /// The outline's box its square goes round: west, south, east, north.
    #[wasm_bindgen(getter, js_name = box)]
    pub fn land_box(&self) -> Option<Vec<f64>> {
        self.pack.land_box().map(Vec::from)
    }

    /// File `k` of `files`, its gzip undone.
    pub fn provide(&mut self, k: usize, data: Vec<u8>) -> Result<(), JsError> {
        let length = data.len();
        if self.pack.provide(k, data) { Ok(()) } else { Err(JsError::new(&format!("file {k} of the pack: {length} bytes"))) }
    }

    /// The land, once every file is in.
    pub fn land(mut self) -> Result<AlpineLand, JsError> {
        let land = self.pack.land().ok_or_else(|| JsError::new("a file of the pack is missing"))?;
        Ok(AlpineLand { view: view::LandView::new(&land), land, slopes: None, forest: None })
    }
}

/// A resort's land for the alpine map. Its pictures are copied out once, for the GPU. Free it after.
#[wasm_bindgen]
pub struct AlpineLand {
    land: pack::AlpineLand,
    view: view::LandView,
    slopes: Option<Slopes>,
    forest: Option<forest::Forest>,
}

/// A square's slopes, each half-size level after the one before: `sizes` points a side, two signed bytes a point.
#[wasm_bindgen(getter_with_clone)]
pub struct AlpineNormals {
    #[wasm_bindgen(readonly)]
    pub sizes: Vec<u32>,
    #[wasm_bindgen(readonly)]
    pub data: Vec<i8>,
}

/// The square's slopes, the rest of them if `begun`.
fn normals_of(square: &pack::Square, half: f64, begun: Option<Slopes>) -> AlpineNormals {
    let mut slopes = begun.unwrap_or_else(|| Slopes::new(square.n, half));
    slopes.rows(square, usize::MAX);
    AlpineNormals {
        sizes: slopes.levels.iter().map(|l| l.n as u32).collect(),
        data: slopes.levels.iter().map(|l| l.data.as_slice()).collect::<Vec<_>>().concat(),
    }
}

/// What a camera sees of the land and its forest (alpine::view::Seen).
#[wasm_bindgen(getter_with_clone)]
pub struct AlpineSeen {
    /// The near land's pieces, 4 floats each, and how many at each stride.
    #[wasm_bindgen(readonly)]
    pub near: Vec<f32>,
    #[wasm_bindgen(readonly, js_name = nearCounts)]
    pub near_counts: Vec<u32>,
    #[wasm_bindgen(readonly)]
    pub far: Vec<f32>,
    #[wasm_bindgen(readonly, js_name = farCounts)]
    pub far_counts: Vec<u32>,
    /// The plots, the nearest first: which one, 1 for the finer spruce, how much of its trees.
    #[wasm_bindgen(readonly)]
    pub plots: Vec<f64>,
}

#[wasm_bindgen]
impl AlpineLand {
    /// A ski day's own land (alpine::day): `n` by `n` heights over a square `half_m` each way, for its scene's unit
    /// `px_m`, its `forest` the day's (forestMap.ts), or made up without one. `growDayForest` plants it.
    #[wasm_bindgen(js_name = ofDay)]
    pub fn of_day(heights: Vec<f32>, n: usize, half_m: f64, px_m: f64, name: &str, forest: Option<Vec<u8>>) -> Result<AlpineLand, JsError> {
        if n < 2 || heights.len() != n * n {
            return Err(JsError::new("n by n heights"));
        }
        let land = day::land(heights, n, half_m, px_m, quality(name)?, forest.and_then(ForestMap::from_bytes).as_ref());
        Ok(AlpineLand { view: view::LandView::new(&land), land, slopes: None, forest: None })
    }

    /// Grows a day's forest, clear of its runs (`points`, 4 floats each), its lifts (`paths`, x, y, z each) and what's
    /// painted on the snow, a bit a pixel as `growForest`'s.
    #[wasm_bindgen(js_name = growDayForest)]
    pub fn grow_day_forest(
        &mut self,
        points: &[f32],
        paths: &[f64],
        px_m: f64,
        size: usize,
        painted: Option<Vec<u8>>,
    ) -> Result<(), JsError> {
        let painted = painted.map(|bits| Painted::from_bits(size, bits).ok_or_else(|| JsError::new("a bit a pixel"))).transpose()?;
        let clearance_m = look().pines.clearance_px * px_m;
        self.forest = Some(day::forest(&mut self.land, px_m, painted, points, paths.as_chunks::<3>().0, clearance_m));
        Ok(())
    }

    /// What it's drawn with, as JSON (alpine::Tier).
    pub fn tier(&self) -> String {
        to_json(&self.land.tier)
    }

    /// How many times larger than planted the trees are drawn.
    #[wasm_bindgen(getter, js_name = treeScale)]
    pub fn tree_scale(&self) -> f64 {
        self.forest.as_ref().map_or(1.0, |f| f.scale)
    }

    #[wasm_bindgen(getter, js_name = halfM)]
    pub fn half_m(&self) -> f64 {
        self.land.half_m
    }

    /// How much of the square there is: half of it each way, metres, east and south.
    #[wasm_bindgen(getter, js_name = cutM)]
    pub fn cut_m(&self) -> Vec<f64> {
        self.land.cut_m.to_vec()
    }

    /// Points a side of the near land, and its heights.
    #[wasm_bindgen(getter)]
    pub fn n(&self) -> usize {
        self.land.near.n
    }

    pub fn heights(&self) -> Vec<f32> {
        self.land.near.heights.clone()
    }

    /// Of the heights as loaded, which may be finer than `heights`.
    pub fn normals(&mut self) -> AlpineNormals {
        normals_of(&self.land.fine, self.land.half_m, self.slopes.take())
    }

    /// Works out `count` rows of `normals` ahead, for a page to draw between them; whether they're all done.
    #[wasm_bindgen(js_name = normalRows)]
    pub fn normal_rows(&mut self, count: usize) -> bool {
        let slopes = self.slopes.get_or_insert_with(|| Slopes::new(self.land.fine.n, self.land.half_m));
        slopes.rows(&self.land.fine, count)
    }

    #[wasm_bindgen(getter, js_name = coverN)]
    pub fn cover_n(&self) -> usize {
        self.land.cover.n
    }

    /// RGBA8: r forest, g bare ground, b ice, a water.
    pub fn cover(&self) -> Vec<u8> {
        self.land.cover.rgba.clone()
    }

    /// The highest point, of the mountains round it too.
    #[wasm_bindgen(getter)]
    pub fn top(&self) -> f64 {
        let far = self.land.round.as_ref().map_or(0.0, |r| r.heights.range().1);
        f64::from(self.land.near.range().1.max(far).max(0.0))
    }

    /// Half the side of the square with the mountains round it to the horizon; none for a cut-out piece.
    #[wasm_bindgen(getter, js_name = farHalfM)]
    pub fn far_half_m(&self) -> Option<f64> {
        self.land.round.as_ref().map(|r| r.half_m)
    }

    #[wasm_bindgen(getter, js_name = farN)]
    pub fn far_n(&self) -> Option<usize> {
        self.land.round.as_ref().map(|r| r.heights.n)
    }

    #[wasm_bindgen(js_name = farHeights)]
    pub fn far_heights(&self) -> Option<Vec<f32>> {
        self.land.round.as_ref().map(|r| r.heights.heights.clone())
    }

    #[wasm_bindgen(js_name = farNormals)]
    pub fn far_normals(&self) -> Option<AlpineNormals> {
        self.land.round.as_ref().map(|r| normals_of(&r.heights, r.half_m, None))
    }

    #[wasm_bindgen(getter, js_name = farCoverN)]
    pub fn far_cover_n(&self) -> Option<usize> {
        self.land.round.as_ref().map(|r| r.cover.n)
    }

    #[wasm_bindgen(js_name = farCover)]
    pub fn far_cover(&self) -> Option<Vec<u8>> {
        self.land.round.as_ref().map(|r| r.cover.rgba.clone())
    }

    /// Grows the forest, clear round `points` (x, z each) and of what's painted on the snow: a bit a pixel of a
    /// picture `size` pixels a side over the land (forest::Painted), or none.
    #[wasm_bindgen(js_name = growForest)]
    pub fn grow_forest(&mut self, points: &[f64], size: usize, painted: Option<Vec<u8>>) -> Result<(), JsError> {
        let painted = match painted {
            Some(bits) => Some(Painted::from_bits(size, bits).ok_or_else(|| JsError::new("a bit a pixel"))?),
            None => None,
        };
        let kept = Kept::new(self.land.half_m, points.as_chunks::<2>().0.iter().copied(), painted);
        self.forest = Some(forest::Forest::grow(&self.land, kept));
        Ok(())
    }

    /// The height the trees' y are over; how many plots there are.
    #[wasm_bindgen(getter, js_name = treeBase)]
    pub fn tree_base(&self) -> f64 {
        self.forest.as_ref().map_or(0.0, |f| f.base)
    }

    #[wasm_bindgen(getter)]
    pub fn plots(&self) -> usize {
        self.forest.as_ref().map_or(0, |f| f.plots.len())
    }

    /// A plot's trees, four u16s each (forest::TREE_BYTES).
    pub fn plant(&self, plot: usize) -> Vec<u16> {
        self.forest.as_ref().map(|f| f.plant(plot)).unwrap_or_default()
    }

    /// What a camera at `eye` sees through `view_proj` (column by column, depth 0 to 1), with `detail` of the
    /// quality's drawn; nothing before the forest is grown.
    pub fn seen(&self, view_proj: &[f64], eye: &[f64], detail: f64) -> Result<AlpineSeen, JsError> {
        let view_proj = view_proj.try_into().map_err(|_| JsError::new("a 4 by 4 matrix"))?;
        let eye = eye.try_into().map_err(|_| JsError::new("x, y, z"))?;
        let seen = self.forest.as_ref().map(|f| self.view.seen(f, view_proj, eye, detail)).unwrap_or_default();
        Ok(AlpineSeen {
            near: seen.near.instances,
            near_counts: seen.near.counts.to_vec(),
            far: seen.far.instances,
            far_counts: seen.far.counts.to_vec(),
            plots: seen.plots.iter().flat_map(|p| [p.plot as f64, f64::from(u8::from(p.fine)), p.share]).collect(),
        })
    }
}

/// Every how many points the land's pieces are drawn at, the finest first.
#[wasm_bindgen(js_name = alpineStrides)]
pub fn alpine_strides() -> Vec<u32> {
    view::STRIDES.iter().map(|&s| s as u32).collect()
}

/// The triangles of a piece drawn at every `stride`-th point.
#[wasm_bindgen(js_name = alpinePieceIndices)]
pub fn alpine_piece_indices(stride: usize) -> Vec<u16> {
    view::piece_indices(stride)
}

/// The spruce, the finer or the plain: 5 floats a vertex, its place and its slope outwards (x, z).
#[wasm_bindgen(js_name = alpineSpruce)]
pub fn alpine_spruce(fine: bool) -> Vec<f32> {
    let (tiers, sides) = if fine { forest::FINE_SPRUCE } else { forest::PLAIN_SPRUCE };
    forest::spruce(tiers, sides)
}

/// How long the map's frames take, and what to draw less when it's too long (alpine::Pace).
#[wasm_bindgen]
#[derive(Default)]
pub struct AlpinePace {
    pace: trailrider_core::alpine::Pace,
}

#[wasm_bindgen]
impl AlpinePace {
    #[wasm_bindgen(constructor)]
    pub fn new() -> AlpinePace {
        AlpinePace::default()
    }

    /// A frame of `ms`; every so many, the middle one's time, the detail to draw from now on, and 1 when the
    /// quality below should be taken the next time. `keep`: only measured.
    pub fn frame(&mut self, ms: f64, keep: bool) -> Option<Vec<f64>> {
        self.pace.frame(ms, keep).map(|p| vec![p.frame_ms, p.detail, f64::from(u8::from(p.too_much))])
    }
}
