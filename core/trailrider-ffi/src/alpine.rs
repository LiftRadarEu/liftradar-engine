//! The alpine map for the phones (docs/alpine-plan.md): a resort's terrain pack as ResortLoader takes it, and what a
//! renderer draws of it, the land in pieces and the forest a tree at a time (core/trailrider-core/src/alpine).

use std::io::Read;
use std::sync::{Arc, Mutex};
use trailrider_core::alpine::forest::{FINE_SPRUCE, Forest, Kept, PLAIN_SPRUCE, Painted, spruce};
use trailrider_core::alpine::pack::{AlpineLand, Credit, Pack, normal_levels};
use trailrider_core::alpine::view::{LandView, STRIDES, piece_indices};
use trailrider_core::alpine::{Pace, Quality};

/// How much of the alpine map a phone loads and draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AlpineQuality {
    Low,
    Medium,
    High,
}

impl From<AlpineQuality> for Quality {
    fn from(q: AlpineQuality) -> Quality {
        match q {
            AlpineQuality::Low => Quality::Low,
            AlpineQuality::Medium => Quality::Medium,
            AlpineQuality::High => Quality::High,
        }
    }
}

impl From<Quality> for AlpineQuality {
    fn from(q: Quality) -> AlpineQuality {
        match q {
            Quality::Low => AlpineQuality::Low,
            Quality::Medium => AlpineQuality::Medium,
            Quality::High => AlpineQuality::High,
        }
    }
}

/// A guess for a phone from its memory (GB) and cores; `apple`: an iPhone or iPad, all of them quick enough for
/// `Medium`. The app keeps what `AlpinePace` finds the phone can draw, and passes that instead the next time.
#[uniffi::export]
pub fn guess_alpine_quality(memory_gb: Option<f64>, cores: Option<u32>, apple: bool) -> AlpineQuality {
    Quality::guess(memory_gb, cores, true, apple).into()
}

/// The next quality down; none under the lowest.
#[uniffi::export]
pub fn alpine_quality_below(quality: AlpineQuality) -> Option<AlpineQuality> {
    Quality::from(quality).below().map(AlpineQuality::from)
}

/// A file of a pack to fetch, or to read from the phone's own copy: its name has its contents' hash in it, so a copy
/// under the same name is never out of date.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TerrainFile {
    pub name: String,
    pub url: String,
    pub bytes: u64,
}

/// A source to name with the map, and where it links.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TerrainCredit {
    pub text: String,
    pub url: String,
}

impl From<&Credit> for TerrainCredit {
    fn from(c: &Credit) -> TerrainCredit {
        TerrainCredit { text: c.text.clone(), url: c.url.clone() }
    }
}

/// A file as fetched, its gzip undone (the phone's HTTP client may have done that already); none when it's broken, or
/// unpacks to over `most` bytes.
fn unzipped(data: Vec<u8>, most: usize) -> Option<Vec<u8>> {
    if !data.starts_with(&[0x1f, 0x8b]) {
        return Some(data);
    }
    let mut out = Vec::with_capacity(most);
    flate2::read::GzDecoder::new(data.as_slice()).take(most as u64 + 1).read_to_end(&mut out).ok()?;
    Some(out)
}

/// The most a file of `n` points a side unpacks to: a cover, four bytes a point.
fn most_bytes(n: usize) -> usize {
    n * n * 4
}

/// Gives a pack its file `name` as fetched; false when it isn't one of its, or is broken.
pub(crate) fn provide(pack: &mut Pack, name: &str, data: Vec<u8>) -> bool {
    let Some(k) = pack.files().iter().position(|f| f.file == name) else { return false };
    unzipped(data, most_bytes(pack.files()[k].n)).is_some_and(|data| pack.provide(k, data))
}

/// A level of a picture of the land's slopes, `n` by `n`: x and z of its unit normal, two signed bytes each.
#[derive(Debug, Clone, uniffi::Record)]
pub struct NormalLevel {
    pub n: u32,
    pub data: Vec<u8>,
}

/// A picture over the land, RGBA8, `n` by `n`, its first and last texels on the land's edges.
#[derive(Debug, Clone, uniffi::Record)]
pub struct CoverPicture {
    pub n: u32,
    pub rgba: Vec<u8>,
}

/// The numbers an alpine map is drawn with.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AlpineInfo {
    pub quality: AlpineQuality,
    /// Half the land's side, metres; its points a side and metres between them are the scene's `terrain`.
    pub half_m: f32,
    /// Half the land there is, metres, east and south: all of it, or a rectangle in its middle for an elongated resort.
    pub cut_east_m: f32,
    pub cut_south_m: f32,
    /// Its highest point, for the shadows.
    pub top: f32,
    /// The height the trees' y are over.
    pub tree_base: f32,
    /// How many times larger than planted the trees are drawn.
    pub tree_scale: f32,
    /// All its trees seen are to be planted in the first frame: a day's, which are few.
    pub at_once: bool,
    /// Texels a side of the light map.
    pub light_px: u32,
    /// Pixels a density-independent pixel to draw at, at most.
    pub dpr: f32,
}

/// What a camera sees of the land and its forest.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AlpineSeen {
    /// The land's pieces as instances, the finest first, 4 f32s each: its first point (column, row), how far its
    /// skirt hangs, metres, and 0.
    pub pieces: Vec<u8>,
    /// How many of them are drawn with each of `piece_indices`, one after the other.
    pub counts: Vec<u32>,
    /// The forest's plots, the nearest first.
    pub plots: Vec<PlotSeen>,
    /// Trees stand this far from the camera, metres; past it the shader paints the forest on the land.
    pub trees_m: f32,
}

/// A plot of the forest to draw.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct PlotSeen {
    pub plot: u32,
    /// As the finer spruce.
    pub fine: bool,
    /// How much of its trees to draw, the first of them.
    pub share: f32,
}

/// A resort's real land and forest, for the renderer: its pictures once, then each frame what the camera sees.
#[derive(uniffi::Object)]
pub struct AlpineMap {
    land: AlpineLand,
    forest: Forest,
    view: LandView,
    at_once: bool,
}

/// A side of the light map, at most.
const LIGHT_PX: usize = 3072;

impl AlpineMap {
    /// The forest grown clear round `points` (x, z: the lifts' ways, the houses) and of what's `painted` on the snow.
    pub(crate) fn new(land: AlpineLand, points: impl IntoIterator<Item = [f64; 2]>, painted: Option<Painted>) -> AlpineMap {
        let forest = Forest::grow(&land, Kept::new(land.half_m, points, painted));
        AlpineMap { view: LandView::new(&land), land, forest, at_once: false }
    }

    /// A ski day's own land with the forest grown on it (trailrider_core::alpine::day).
    pub(crate) fn of_day(land: AlpineLand, forest: Forest) -> AlpineMap {
        AlpineMap { view: LandView::new(&land), land, forest, at_once: true }
    }
}

#[uniffi::export]
impl AlpineMap {
    pub fn info(&self) -> AlpineInfo {
        let light_px = LIGHT_PX.min((self.land.near.n - 1) * self.land.tier.light as usize);
        AlpineInfo {
            quality: self.land.quality.into(),
            half_m: self.land.half_m as f32,
            cut_east_m: self.land.cut_m[0] as f32,
            cut_south_m: self.land.cut_m[1] as f32,
            top: self.land.near.range().1,
            tree_base: self.forest.base as f32,
            tree_scale: self.forest.scale as f32,
            at_once: self.at_once,
            light_px: light_px as u32,
            dpr: self.land.tier.dpr as f32,
        }
    }

    /// The land's slopes, the finest first, each level half as many points a side as the one before, down to one.
    pub fn normals(&self) -> Vec<NormalLevel> {
        let levels = normal_levels(&self.land.fine, self.land.half_m);
        levels.into_iter().map(|l| NormalLevel { n: l.n as u32, data: l.data.into_iter().map(|v| v as u8).collect() }).collect()
    }

    /// What covers the land: r forest, g bare ground, b ice, a water.
    pub fn cover(&self) -> CoverPicture {
        CoverPicture { n: self.land.cover.n as u32, rgba: self.land.cover.rgba.clone() }
    }

    /// The triangles of a piece of land, u16s, at each detail it's drawn in, the finest first. A piece's points are
    /// numbered row by row, 65 a side, then again for its skirt.
    pub fn piece_indices(&self) -> Vec<Vec<u8>> {
        STRIDES.iter().map(|&s| piece_indices(s).into_iter().flat_map(u16::to_le_bytes).collect()).collect()
    }

    /// A spruce one metre tall, 5 f32s a vertex: its place and its slope outwards (x, z).
    pub fn spruce(&self, fine: bool) -> Vec<u8> {
        let (tiers, sides) = if fine { FINE_SPRUCE } else { PLAIN_SPRUCE };
        spruce(tiers, sides).into_iter().flat_map(f32::to_le_bytes).collect()
    }

    /// A plot's trees, 8 bytes each: u16 x and z over the land, y in 0.1 m over `tree_base`, then the tree's height
    /// (high byte, 0.15 m) and a seed. A few milliseconds' work: a few plots a frame.
    pub fn plant(&self, plot: u32) -> Vec<u8> {
        self.forest.plant(plot as usize).into_iter().flat_map(u16::to_le_bytes).collect()
    }

    /// What a camera sees, from a Frame's `view_proj_unit_depth` and `eye`, with `detail` of the quality's drawn
    /// (AlpinePace), 1 all of it; nothing for a matrix that isn't one.
    pub fn seen(&self, view_proj_unit_depth: Vec<f32>, eye: Vec<f32>, detail: f64) -> AlpineSeen {
        let trees_m = self.view.trees_m(detail) as f32;
        let (Ok(m), Ok(eye)) = (<[f32; 16]>::try_from(view_proj_unit_depth), <[f32; 3]>::try_from(eye)) else {
            return AlpineSeen { pieces: Vec::new(), counts: vec![0; STRIDES.len()], plots: Vec::new(), trees_m };
        };
        let seen = self.view.seen(&self.forest, &m.map(f64::from), eye.map(f64::from), detail);
        AlpineSeen {
            pieces: seen.near.instances.into_iter().flat_map(f32::to_le_bytes).collect(),
            counts: seen.near.counts.to_vec(),
            plots: seen.plots.iter().map(|p| PlotSeen { plot: p.plot as u32, fine: p.fine, share: p.share as f32 }).collect(),
            trees_m,
        }
    }
}

/// What AlpinePace makes of the last frames.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct PaceFound {
    /// The middle one of their times.
    pub frame_ms: f64,
    /// How much of the quality's detail to draw from now on, for `seen`.
    pub detail: f64,
    /// Slow with the least drawn: the app should keep the quality below for the next time.
    pub too_much: bool,
}

/// How long the map's frames take while the camera moves, and how much less to draw when that's too long.
#[derive(uniffi::Object, Default)]
pub struct AlpinePace {
    pace: Mutex<Pace>,
}

#[uniffi::export]
impl AlpinePace {
    #[uniffi::constructor]
    pub fn new() -> Arc<AlpinePace> {
        Arc::default()
    }

    /// A frame that took `ms`, the camera moving; every so many, what it makes of them.
    pub fn frame(&self, ms: f64) -> Option<PaceFound> {
        let mut pace = self.pace.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        pace.frame(ms, false).map(|p| PaceFound { frame_ms: p.frame_ms, detail: p.detail, too_much: p.too_much })
    }
}
