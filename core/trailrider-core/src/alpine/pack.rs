//! Reading a resort's terrain pack: its meta.json says which files there are; `Pack` names those a quality takes,
//! is given them as fetched (their gzip undone), and makes the land of them.

use super::{Quality, Tier};
use crate::math::js_round;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

/// Where liftradar keeps the packs.
const PACKS: &str = "https://terrain.liftradar.eu/terrain/v1";

/// The address of a file of `resort`'s (<country>/<id>) pack: `meta.json`, or one it names.
pub fn file_url(resort: &str, file: &str) -> String {
    format!("{PACKS}/{resort}/{file}")
}

/// A source to name with the map.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Credit {
    pub text: String,
    pub url: String,
}

/// A file of a pack: `n` points a side, the lowest at `min` metres (a cover's has none).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct PackFile {
    pub file: String,
    pub n: usize,
    /// As packed, to download.
    pub bytes: u64,
    #[serde(default)]
    pub min: f64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Meta {
    v: u32,
    half_m: f64,
    margin_m: f64,
    /// None in the first packs.
    #[serde(rename = "box", default)]
    land_box: Option<[f64; 4]>,
    #[serde(default)]
    far_half_m: Option<f64>,
    /// How much of the square an elongated resort's `cut_heights` and `cut_cover` have: half of it each way, metres, east
    /// and south.
    #[serde(default)]
    cut_m: Option<[f64; 2]>,
    /// As `heights` and `cover`, the same size, what's outside `cut_m` left out: a fraction to download.
    #[serde(default)]
    cut_heights: BTreeMap<String, PackFile>,
    #[serde(default)]
    cut_cover: BTreeMap<String, PackFile>,
    heights: BTreeMap<String, PackFile>,
    cover: BTreeMap<String, PackFile>,
    #[serde(default)]
    far: BTreeMap<String, PackFile>,
    #[serde(default)]
    far_cover: BTreeMap<String, PackFile>,
    #[serde(default)]
    credits: Vec<Credit>,
}

/// Heights `n` by `n`, row by row, north first.
#[derive(Clone, Debug, PartialEq)]
pub struct Square {
    pub n: usize,
    pub heights: Vec<f32>,
}

impl Square {
    /// Bilinear height at x, z of a square `half` metres each way.
    pub fn at(&self, half: f64, x: f64, z: f64) -> f64 {
        let last = self.n as f64;
        let at = |v: f64| ((v + half) / (2.0 * half) * (last - 1.0)).max(0.0).min(last - 1.001);
        let (fx, fz) = (at(x), at(z));
        let (c, r) = (fx.floor() as usize, fz.floor() as usize);
        let (tx, tz) = (fx - c as f64, fz - r as f64);
        let h = |rr: usize, cc: usize| f64::from(self.heights[rr * self.n + cc]);
        (h(r, c) * (1.0 - tx) + h(r, c + 1) * tx) * (1.0 - tz) + (h(r + 1, c) * (1.0 - tx) + h(r + 1, c + 1) * tx) * tz
    }

    /// The lowest and the highest.
    pub fn range(&self) -> (f32, f32) {
        self.heights.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), &h| (low.min(h), high.max(h)))
    }
}

/// What covers the land, RGBA8, `n` by `n`: r forest, g bare ground, b ice, a water.
#[derive(Clone, Debug, PartialEq)]
pub struct Cover {
    pub n: usize,
    pub rgba: Vec<u8>,
}

/// The mountains round a resort to the horizon, in the packs that have them.
#[derive(Clone, Debug, PartialEq)]
pub struct Round {
    pub half_m: f64,
    pub heights: Square,
    pub cover: Cover,
}

/// A resort's land for the alpine map, at a quality.
#[derive(Clone, Debug)]
pub struct AlpineLand {
    pub quality: Quality,
    pub tier: Tier,
    /// Half the near square's side, metres.
    pub half_m: f64,
    /// How much of the square is there: half of it each way, metres, east and south. All of it, but for an elongated
    /// resort's, cut out as a rectangle.
    pub cut_m: [f64; 2],
    /// The near land at the tier's grid.
    pub near: Arc<Square>,
    /// The heights as loaded, for the light: `near` itself where they're no finer.
    pub fine: Arc<Square>,
    pub cover: Arc<Cover>,
    /// Without them the square is a cut-out piece.
    pub round: Option<Round>,
}

/// A pack being loaded at a quality.
#[derive(Clone, Debug)]
pub struct Pack {
    meta: Meta,
    quality: Quality,
    /// Metres between the points of the heights it takes.
    finest: u32,
    /// Heights and cover, then the far ones' where there are any.
    files: Vec<PackFile>,
    given: Vec<Option<Vec<u8>>>,
}

impl Pack {
    /// The pack whose meta.json this is, at `quality`; none when it isn't one this reads, or has no files for it.
    pub fn read(meta: &str, quality: Quality) -> Option<Pack> {
        let meta: Meta = serde_json::from_str(meta).ok().filter(|m: &Meta| m.v == 1)?;
        let tier = quality.tier();
        // A wide resort has no file as fine as 5 m.
        let finest = if meta.heights.contains_key(&tier.heights.to_string()) { tier.heights } else { tier.grid };
        let (heights, cover) = (finest.to_string(), tier.cover.to_string());
        let round = meta.far_half_m.is_some() && !meta.far.is_empty() && !meta.far_cover.is_empty();
        // With the mountains round it the whole square is drawn.
        let cut = meta.cut_m.filter(|_| !round).and(meta.cut_heights.get(&heights)).zip(meta.cut_cover.get(&cover));
        let (heights, cover) = cut.or_else(|| meta.heights.get(&heights).zip(meta.cover.get(&cover)))?;
        let mut files = vec![heights.clone(), cover.clone()];
        if round {
            let far = tier.far.to_string();
            files.extend([meta.far.get(&far)?.clone(), meta.far_cover.get(&far)?.clone()]);
        }
        // Their names go into addresses and paths on the phone: names only.
        if files.iter().any(|f| f.n < 2 || f.file.is_empty() || f.file.contains(['/', '\\', ':']) || f.file.starts_with('.')) {
            return None;
        }
        let given = vec![None; files.len()];
        Some(Pack { meta, quality, finest, files, given })
    }

    /// Without the mountains round it, for an engine that draws only the cut-out piece.
    pub fn cut_out(mut self) -> Pack {
        self.files.truncate(2);
        self.given.truncate(2);
        self
    }

    pub fn quality(&self) -> Quality {
        self.quality
    }

    /// The files it wants, beside its meta.json, each `provide`d by its place here.
    pub fn files(&self) -> &[PackFile] {
        &self.files
    }

    /// The margin of land round the outline, metres.
    pub fn margin_m(&self) -> f64 {
        self.meta.margin_m
    }

    /// The outline's box its square goes round (west, south, east, north), as it was when it was made.
    pub fn land_box(&self) -> Option<[f64; 4]> {
        self.meta.land_box
    }

    pub fn credits(&self) -> &[Credit] {
        &self.meta.credits
    }

    /// What all its files take to download.
    pub fn bytes(&self) -> u64 {
        self.files.iter().map(|f| f.bytes).sum()
    }

    /// File `k`, its gzip undone; false when it isn't as long as its meta says.
    pub fn provide(&mut self, k: usize, data: Vec<u8>) -> bool {
        let Some(file) = self.files.get(k) else { return false };
        let point = if k.is_multiple_of(2) { 2 } else { 4 };
        if data.len() != file.n * file.n * point {
            return false;
        }
        self.given[k] = Some(data);
        true
    }

    /// Whether every file is in.
    pub fn complete(&self) -> bool {
        self.given.iter().all(Option::is_some)
    }

    /// How much of the square to draw (AlpineLand's `cut_m`).
    fn cut_m(&self) -> [f64; 2] {
        let half = self.meta.half_m;
        // With the mountains round it there's no edge to cut.
        if self.files.len() > 2 {
            return [half; 2];
        }
        let cut = self.meta.cut_m.or_else(|| Some(cut_round(self.meta.land_box?, half)));
        cut.unwrap_or([half; 2]).map(|c| if c > 0.0 { c.min(half) } else { half })
    }

    /// The land, once every file is in; none before. It takes the files with it: they aren't in any more.
    pub fn land(&mut self) -> Option<AlpineLand> {
        let tier = self.quality.tier();
        if !self.complete() {
            return None;
        }
        let mut given = std::mem::replace(&mut self.given, vec![None; self.files.len()]).into_iter();
        let mut next = || given.next().flatten();
        let half_m = self.meta.half_m;
        let square = |file: &PackFile, data: Vec<u8>| decode_heights(&data, file.n, file.min);
        let mut fine = square(&self.files[0], next()?)?;
        let mut cover = decode_cover(&next()?, self.files[1].n)?;
        let cut_m = self.cut_m();
        if cut_m != [half_m; 2] {
            fine.cut_out(half_m, cut_m);
            cover.cut_out(half_m, cut_m);
        }
        let round = match (self.files.get(2), self.files.get(3)) {
            (Some(far), Some(far_cover)) => {
                Some(Round { half_m: self.meta.far_half_m?, heights: square(far, next()?)?, cover: decode_cover(&next()?, far_cover.n)? })
            }
            _ => None,
        };
        if let Some(round) = &round {
            join(&mut fine, half_m, &round.heights, round.half_m);
        }
        let fine = Arc::new(fine);
        let every = (tier.grid / self.finest) as usize;
        let near = if every == 1 { Arc::clone(&fine) } else { Arc::new(every_nth(&fine, every)) };
        Some(AlpineLand { quality: self.quality, tier, half_m, cut_m, near, fine, cover: Arc::new(cover), round })
    }
}

/// At least this much land, metres, is left beside an elongated resort's outline: the slopes across its valley.
const BESIDE_M: f64 = 2500.0;
/// A rectangle is cut when it's this much narrower than the square, or more; otherwise it's hardly worth it.
const NARROW: f64 = 0.75;
/// It's a whole number of these wide, so its edges lie on points of every grid (pack.py).
const CUT_STEP_M: f64 = 40.0;

/// How much of a square `half` metres each way round an outline's `land_box` (west, south, east, north) is worth drawing:
/// half of it each way, east and south. pack.py's `cut_round` is the same.
fn cut_round([west, south, east, north]: [f64; 4], half: f64) -> [f64; 2] {
    let scale = crate::earth::EARTH_CIRCUMFERENCE_M * ((south + north) / 2.0).to_radians().cos();
    let [from, to] = [crate::earth::to_mercator(west, north), crate::earth::to_mercator(east, south)];
    [0, 1].map(|i| {
        let side = (to[i] - from[i]) / 2.0 * scale + BESIDE_M;
        let cut = (side / CUT_STEP_M).ceil() * CUT_STEP_M;
        if cut <= half * NARROW { cut } else { half }
    })
}

/// The points along a side, of `n` over `half` metres each way, that `cut` has: the first and the last.
fn points_in(n: usize, half: f64, cut: f64) -> (usize, usize) {
    let out = ((half - cut) / (2.0 * half) * (n as f64 - 1.0)).round().max(0.0) as usize;
    let out = out.min((n - 1) / 2);
    (out, n - 1 - out)
}

impl Square {
    /// Outside `cut` the land goes on as it is at its edge, whatever was there: no cliff for the light to find.
    fn cut_out(&mut self, half: f64, cut: [f64; 2]) {
        let n = self.n;
        let [(west, east), (north, south)] = cut.map(|c| points_in(n, half, c));
        for row in self.heights.chunks_exact_mut(n) {
            let (first, last) = (row[west], row[east]);
            row[..west].fill(first);
            row[east..].fill(last);
        }
        for r in (0..north).chain(south + 1..n) {
            let edge = r.clamp(north, south) * n;
            self.heights.copy_within(edge..edge + n, r * n);
        }
    }
}

impl Cover {
    /// Outside `cut` nothing covers the land.
    fn cut_out(&mut self, half: f64, cut: [f64; 2]) {
        let n = self.n;
        let [(west, east), (north, south)] = cut.map(|c| points_in(n, half, c));
        for (k, texel) in self.rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            if !(west..=east).contains(&(k % n)) || !(north..=south).contains(&(k / n)) {
                *texel = [0; 4];
            }
        }
    }
}

/// The square at every `every`-th point.
fn every_nth(fine: &Square, every: usize) -> Square {
    let n = (fine.n - 1) / every + 1;
    let heights = (0..n * n).map(|i| fine.heights[(i / n) * every * fine.n + (i % n) * every]).collect();
    Square { n, heights }
}

/// pack.py's write_heights, undone: each height as tenths of a metre over `min`, less what its neighbours before it
/// say it is, all the low bytes and then all the high ones.
pub fn decode_heights(data: &[u8], n: usize, min: f64) -> Option<Square> {
    let count = n * n;
    if data.len() != count * 2 {
        return None;
    }
    let mut q = vec![0u16; count];
    for i in 0..count {
        let (row, col) = (i >= n, !i.is_multiple_of(n));
        let guess = match (row, col) {
            (true, true) => q[i - 1].wrapping_add(q[i - n]).wrapping_sub(q[i - n - 1]),
            (false, true) => q[i - 1],
            (true, false) => q[i - n],
            (false, false) => 0,
        };
        q[i] = guess.wrapping_add(u16::from_le_bytes([data[i], data[count + i]]));
    }
    Some(Square { n, heights: q.into_iter().map(|v| (min + f64::from(v) / 10.0) as f32).collect() })
}

/// pack.py's write_cover, undone: a plane a channel.
fn decode_cover(data: &[u8], n: usize) -> Option<Cover> {
    let count = n * n;
    if data.len() != count * 4 {
        return None;
    }
    let mut rgba = vec![0u8; count * 4];
    for (i, out) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        *out = [data[i], data[count + i], data[2 * count + i], data[3 * count + i]];
    }
    Some(Cover { n, rgba })
}

/// The near land runs into the far over its outer strip, so there's no step where they meet.
const JOIN_M: f64 = 400.0;

fn join(near: &mut Square, half: f64, far: &Square, far_half: f64) {
    let n = near.n;
    let step = (2.0 * half) / (n as f64 - 1.0);
    let strip = (JOIN_M / step).ceil();
    for r in 0..n {
        for c in 0..n {
            let inside = r.min(c).min(n - 1 - r).min(n - 1 - c) as f64;
            if inside >= strip {
                continue;
            }
            let t = inside / strip;
            let out = far.at(far_half, c as f64 * step - half, r as f64 * step - half);
            let h = &mut near.heights[r * n + c];
            *h = (out + (f64::from(*h) - out) * t * t * (3.0 - 2.0 * t)) as f32;
        }
    }
}

/// A level of the land's slopes, `n` by `n`: x and z of its unit normal, two signed bytes a point.
#[derive(Clone, Debug, PartialEq)]
pub struct Normals {
    pub n: usize,
    pub data: Vec<i8>,
}

/// The slopes of a square `half` metres each way, and each half-size level after them, down to one point.
pub fn normal_levels(square: &Square, half: f64) -> Vec<Normals> {
    let mut slopes = Slopes::new(square.n, half);
    slopes.rows(square, usize::MAX);
    slopes.levels
}

/// `normal_levels` some rows at a time, for a web page to draw between them.
pub struct Slopes {
    half: f64,
    /// The levels so far, the last one's first `row` rows done.
    pub levels: Vec<Normals>,
    row: usize,
}

impl Slopes {
    pub fn new(n: usize, half: f64) -> Slopes {
        Slopes { half, levels: vec![Normals { n, data: vec![0; n * n * 2] }], row: 0 }
    }

    /// The next `count` rows, of the same square each time; whether those were the last.
    pub fn rows(&mut self, square: &Square, count: usize) -> bool {
        let mut left = count;
        while left > 0 {
            let (level, before) = self.levels.split_last_mut().expect("the first level is there from the start");
            let rows = self.row..level.n.min(self.row.saturating_add(left));
            let out = &mut level.data[rows.start * level.n * 2..rows.end * level.n * 2];
            match before.last() {
                None => slope_rows(square, self.half, rows.clone(), out),
                Some(finer) => halved_rows(finer, level.n, rows.clone(), out),
            }
            left -= rows.len();
            self.row = rows.end;
            if self.row == level.n {
                let half = level.n >> 1;
                if half == 0 {
                    return true;
                }
                self.levels.push(Normals { n: half, data: vec![0; half * half * 2] });
                self.row = 0;
            }
        }
        false
    }
}

fn slope_rows(Square { n, heights }: &Square, half: f64, rows: Range<usize>, out: &mut [i8]) {
    let n = *n;
    let step = (2.0 * half) / (n as f64 - 1.0);
    let row = |r: usize| &heights[r * n..][..n];
    for (r, out) in rows.zip(out.chunks_exact_mut(n * 2)) {
        let (here, up, down) = (row(r), row(r.saturating_sub(1)), row((r + 1).min(n - 1)));
        for (c, out) in out.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            let x = f64::from(here[c.saturating_sub(1)]) - f64::from(here[(c + 1).min(n - 1)]);
            let z = f64::from(up[c]) - f64::from(down[c]);
            let k = 127.0 / (x * x + z * z + 4.0 * step * step).sqrt();
            *out = [js_round(x * k) as i8, js_round(z * k) as i8];
        }
    }
}

/// Rows of the level `m` points a side after `from`, each point the mean of four.
fn halved_rows(from: &Normals, m: usize, rows: Range<usize>, out: &mut [i8]) {
    for (r, out) in rows.zip(out.chunks_exact_mut(m * 2)) {
        for (k, to) in out.iter_mut().enumerate() {
            let i = (r * 2 * from.n + (k >> 1) * 2) * 2 + (k & 1);
            let sum: i32 = [i, i + 2, i + from.n * 2, i + from.n * 2 + 2].iter().map(|&j| i32::from(from.data[j])).sum();
            *to = (sum >> 2) as i8;
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// pack.py's write_heights, before the gzip.
    pub fn encode(heights: &[f64], n: usize, min: f64) -> Vec<u8> {
        let q: Vec<i64> = heights.iter().map(|h| ((h - min) * 10.0).round() as i64).collect();
        let mut out = vec![0u8; n * n * 2];
        for (i, &v) in q.iter().enumerate() {
            let guess = match (i >= n, i % n > 0) {
                (true, true) => q[i - 1] + q[i - n] - q[i - n - 1],
                (false, true) => q[i - 1],
                (true, false) => q[i - n],
                (false, false) => 0,
            };
            let [low, high] = ((v - guess) as u16).to_le_bytes();
            (out[i], out[n * n + i]) = (low, high);
        }
        out
    }

    #[test]
    fn slopes_a_few_rows_at_a_time_come_to_the_same() {
        let n = 21;
        let square = Square { n, heights: (0..n * n).map(|k| ((k * 7919) % 613) as f32).collect() };
        let mut slopes = Slopes::new(n, 200.0);
        while !slopes.rows(&square, 4) {}
        assert_eq!(slopes.levels, normal_levels(&square, 200.0));
        assert_eq!(slopes.levels.iter().map(|l| l.n).collect::<Vec<_>>(), [21, 10, 5, 2, 1]);
    }

    #[test]
    fn heights_come_back_as_packed_cliffs_too() {
        let n = 5;
        let heights: Vec<f64> = (0..n * n).map(|i| 500.0 + ((i * 7919) % 3000) as f64 + (i % 10) as f64 / 10.0).collect();
        let back = decode_heights(&encode(&heights, n, 500.0), n, 500.0).unwrap();
        for (h, b) in heights.iter().zip(&back.heights) {
            assert!((h - f64::from(*b)).abs() < 0.05, "{h} {b}");
        }
        assert!(decode_heights(&[0; 3], n, 0.0).is_none());
    }

    #[test]
    fn normals_lean_downhill_down_to_one_point() {
        let n = 9;
        let heights = (0..n * n).map(|i| (i % n) as f32 * 10.0).collect(); // rising east, 45 degrees
        let levels = normal_levels(&Square { n, heights }, 40.0);
        let middle = (4 * n + 4) * 2;
        assert_eq!(levels[0].data[middle..middle + 2], [-90, 0]); // 127 · sin 45°
        assert_eq!(levels.iter().map(|l| l.n).collect::<Vec<_>>(), [9, 4, 2, 1]);
    }

    const META: &str = r#"{"v": 1, "resort": "at/x", "halfM": 40, "marginM": 5, "box": [11.0, 47.0, 11.1, 47.1],
        "credits": [{"text": "Mapterhorn", "url": "https://mapterhorn.com/attribution"}],
        "heights": {"5": {"file": "h5.gz", "n": 17, "min": 100, "bytes": 7}, "10": {"file": "h10.gz", "n": 9, "min": 100, "bytes": 5}},
        "cover": {"10": {"file": "c10.gz", "n": 9, "bytes": 3}}}"#;

    #[test]
    fn a_pack_takes_the_files_of_its_quality() {
        let mut pack = Pack::read(META, Quality::High).unwrap();
        assert_eq!(pack.files().iter().map(|f| f.file.as_str()).collect::<Vec<_>>(), ["h5.gz", "c10.gz"]);
        assert_eq!((pack.bytes(), pack.margin_m(), pack.land_box()), (10, 5.0, Some([11.0, 47.0, 11.1, 47.1])));
        let heights: Vec<f64> = (0..17 * 17).map(|i| 100.0 + i as f64).collect();
        assert!(!pack.provide(0, vec![0; 5]), "not as long as it says");
        assert!(pack.provide(0, encode(&heights, 17, 100.0)));
        assert!(!pack.complete() && pack.land().is_none());
        assert!(pack.provide(1, (0..9 * 9 * 4).map(|i| (i / 81) as u8).collect()));
        let land = pack.land().unwrap();
        assert_eq!((land.fine.n, land.near.n), (17, 9));
        assert_eq!(land.near.heights[10], land.fine.heights[2 * 17 + 2]);
        assert_eq!(land.cover.rgba[..8], [0, 1, 2, 3, 0, 1, 2, 3]);
        assert_eq!(land.near.at(40.0, -30.0, -30.0), f64::from(land.near.heights[10]));

        assert_eq!(Pack::read(META, Quality::Medium).unwrap().files()[0].file, "h10.gz");
        assert!(Pack::read(META, Quality::Low).is_none(), "no file for it");
        assert!(Pack::read("<!doctype html>", Quality::High).is_none());
        assert!(Pack::read(&META.replace("\"v\": 1", "\"v\": 2"), Quality::High).is_none(), "a newer kind");
        assert!(Pack::read(&META.replace("h5.gz", "../h5.gz"), Quality::High).is_none(), "a name, not a path");
    }

    /// Zillertal Arena's outline's box: 19.4 km by 4.8 km.
    const LONG: [f64; 4] = [11.874, 47.212, 12.131, 47.255];

    #[test]
    fn an_elongated_resort_is_cut_as_a_rectangle_a_square_one_is_not() {
        let [east, south] = cut_round(LONG, 10560.0);
        assert_eq!(east, 10560.0, "the long way all of it");
        assert!((4800.0..5000.0).contains(&south) && south % 40.0 == 0.0, "{south}");
        assert_eq!(cut_round([11.0, 47.0, 11.1, 47.06], 4600.0), [4600.0; 2], "about as wide as it's long");
        assert_eq!(cut_round([11.0, 47.0, 11.03, 47.002], 1940.0), [1940.0; 2], "small: the land beside it takes it all");
    }

    #[test]
    fn what_is_cut_off_goes_on_as_the_edge_with_nothing_on_it() {
        let n = 9; // 10 m apart
        let mut land = Square { n, heights: (0..n * n).map(|i| i as f32).collect() };
        land.cut_out(40.0, [40.0, 20.0]);
        assert_eq!(land.heights[..9], land.heights[18..27]);
        assert_eq!(land.heights[18 + 4], 22.0);
        assert_eq!(land.heights[8 * 9 + 4], 58.0, "the last row kept is the seventh");
        let mut cover = Cover { n, rgba: vec![255; n * n * 4] };
        cover.cut_out(40.0, [20.0, 40.0]);
        assert_eq!((cover.rgba[4], cover.rgba[2 * 4], cover.rgba[6 * 4], cover.rgba[7 * 4]), (0, 255, 255, 0));
    }

    #[test]
    fn a_pack_with_a_cut_has_its_smaller_files_taken() {
        let meta = META.replace(
            "\"credits\"",
            r#""cutM": [40, 20], "cutHeights": {"5": {"file": "x5.gz", "n": 17, "min": 100, "bytes": 2}},
            "cutCover": {"10": {"file": "x10.gz", "n": 9, "bytes": 1}}, "credits""#,
        );
        let mut pack = Pack::read(&meta, Quality::High).unwrap();
        assert_eq!(pack.files().iter().map(|f| f.file.as_str()).collect::<Vec<_>>(), ["x5.gz", "x10.gz"]);
        assert!(pack.provide(0, encode(&[100.0; 17 * 17], 17, 100.0)) && pack.provide(1, vec![9; 9 * 9 * 4]));
        let land = pack.land().unwrap();
        assert_eq!((land.cut_m, land.cover.rgba[0], land.cover.rgba[4 * 9 * 4]), ([40.0, 20.0], 0, 9));
        // None of them for this quality: the whole square's.
        assert_eq!(Pack::read(&meta, Quality::Medium).unwrap().files()[0].file, "h10.gz");
    }

    #[test]
    fn the_near_land_runs_into_the_mountains_round_it() {
        let mut near = Square { n: 101, heights: vec![500.0; 101 * 101] };
        join(&mut near, 500.0, &Square { n: 2, heights: vec![100.0; 4] }, 2000.0);
        assert_eq!(near.heights[0], 100.0);
        assert_eq!(near.heights[50 * 101 + 50], 500.0);
        let part = near.heights[50 * 101 + 20];
        assert!(part > 250.0 && part < 350.0, "half way: {part}");
    }
}
