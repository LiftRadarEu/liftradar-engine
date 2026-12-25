//! A ski day's forest as it is: the `landcover` layer of OpenFreeMap's vector tiles (OpenMapTiles' `wood` class, ©
//! OpenStreetMap contributors), drawn over the day's square of land. woods.rs grows every world's trees on it, and makes
//! a forest up only where there is no map.
//!
//! The platform fetches OpenFreeMap's TileJSON (`towns::TILEJSON_URL`) and the few tiles this names, and hands them over
//! as they come (decompressed); the rest is here.

use crate::alpine::forest::Painted;
use crate::towns::{Outline, tiles_at};

/// Points a side of the map: a ski day's land is some 10 to 20 km, so 10 to 20 m apart.
const POINTS: usize = 1024;
/// Pixels a side of the picture the forests are drawn in, for each point of the map.
const FINER: usize = 2;
/// About this many tiles a side, one more where the land lies across them.
const TILES: f64 = 3.0;
/// The tiles' zooms used: the deeper have no finer forests, the higher only the large ones.
const ZOOMS: [f64; 2] = [9.0, 13.0];

/// How much of the ground is forest, a byte a point, `n` by `n` over the day's square, its first and last points on
/// the square's edges, north first.
#[derive(Clone, Debug, PartialEq)]
pub struct ForestMap {
    n: usize,
    density: Vec<u8>,
}

impl ForestMap {
    /// From `bytes` of another; none when they aren't a square of them.
    pub fn from_bytes(density: Vec<u8>) -> Option<ForestMap> {
        let n = density.len().isqrt();
        (n > 1 && n * n == density.len()).then_some(ForestMap { n, density })
    }

    pub fn bytes(&self) -> &[u8] {
        &self.density
    }

    /// Points a side.
    pub fn n(&self) -> usize {
        self.n
    }

    /// How much is forest, 0 to 1, at `u, v`: 0 to 1 across the square, from the west and from the north.
    pub fn at(&self, u: f64, v: f64) -> f64 {
        let last = (self.n - 1) as f64;
        let place = |w: f64| {
            let p = (w * last).clamp(0.0, last);
            let i = (p.floor() as usize).min(self.n - 2);
            (i, p - i as f64)
        };
        let ((c, across), (r, down)) = (place(u), place(v));
        let point = |r: usize, c: usize| f64::from(self.density[r * self.n + c]);
        let row = |r: usize| point(r, c) * (1.0 - across) + point(r, c + 1) * across;
        (row(r) * (1.0 - down) + row(r + 1) * down) / 255.0
    }
}

/// A day's forest being put together from its tiles.
#[derive(Clone, Debug)]
pub struct ForestMapBuilder {
    /// The square's north-west corner and side, in web mercator (0 to 1 across the world).
    corner: [f64; 2],
    side: f64,
    /// The tiles it takes, and which of them are in.
    tiles: Vec<([u32; 3], bool)>,
    picture: Painted,
    /// Whether the tiles say anything of what covers the land: where nobody mapped it, no forest means nothing.
    mapped: bool,
}

impl ForestMapBuilder {
    /// For a square of land: its middle `centre` and half its side `half`, in the local units of `origin` (web mercator)
    /// and `unit_m`.
    pub fn new(origin: [f64; 2], unit_m: f64, centre: [f64; 2], half: f64) -> ForestMapBuilder {
        let side = 2.0 * half / unit_m;
        let zoom = (TILES / side).log2().floor().clamp(ZOOMS[0], ZOOMS[1]) as u32;
        ForestMapBuilder {
            corner: [0, 1].map(|k| origin[k] + (centre[k] - half) / unit_m),
            side,
            tiles: tiles_at(zoom, origin, unit_m, centre, half).into_iter().map(|tile| (tile, false)).collect(),
            picture: Painted::new(POINTS * FINER),
            mapped: false,
        }
    }

    /// The tiles still wanted, as [zoom, x, y].
    pub fn wanted(&self) -> Vec<[u32; 3]> {
        self.tiles.iter().filter(|(_, given)| !given).map(|&(tile, _)| tile).collect()
    }

    /// A tile's protobuf, decompressed (empty for a tile with nothing on it); false when it can't be read or wasn't asked
    /// for.
    pub fn provide(&mut self, tile: [u32; 3], pbf: &[u8]) -> bool {
        let Some(given) = self.tiles.iter_mut().find(|(t, _)| *t == tile).map(|(_, given)| given) else { return false };
        let Some(cover) = crate::towns::land_cover(pbf, tile) else { return false };
        *given = true;
        self.mapped |= cover.mapped;
        let scale = self.picture.size() as f64 / self.side;
        for wood in cover.woods {
            let rings: Vec<Outline> =
                wood.iter().map(|ring| ring.iter().map(|p| [0, 1].map(|k| (p[k] - self.corner[k]) * scale)).collect()).collect();
            self.picture.area(&rings);
        }
        true
    }

    /// The map, once all its tiles are in; none before, or where what covers the land isn't mapped.
    pub fn build(&self) -> Option<ForestMap> {
        if !self.mapped || self.tiles.iter().any(|(_, given)| !given) {
            return None;
        }
        // Each point the share of forest in the pixels round it, about a point's width each way: a soft edge.
        let size = self.picture.size();
        let reach = FINER as f64;
        let near = |k: usize| {
            let middle = k as f64 / (POINTS - 1) as f64 * size as f64;
            ((middle - reach).round().max(0.0) as usize)..((middle + reach).round() as usize).min(size)
        };
        let density = (0..POINTS * POINTS)
            .map(|k| {
                let (rows, cols) = (near(k / POINTS), near(k % POINTS));
                let all = rows.len() * cols.len();
                let wood = rows.flat_map(|y| cols.clone().map(move |x| (x, y))).filter(|&(x, y)| self.picture.get(x, y)).count();
                (wood * 255 / all) as u8
            })
            .collect();
        Some(ForestMap { n: POINTS, density })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::earth::{EARTH_CIRCUMFERENCE_M, to_mercator};
    use crate::towns::test_tiles::{landcover, nothing};

    /// 16 km of ground in the Tatras, and the tiles it takes.
    fn builder() -> ForestMapBuilder {
        let half = 8000.0 / 49.25f64.to_radians().cos();
        ForestMapBuilder::new(to_mercator(19.98, 49.25), EARTH_CIRCUMFERENCE_M, [0.0, 0.0], half)
    }

    #[test]
    fn a_day_takes_a_few_tiles() {
        for km in [2.0, 6.0, 16.0, 40.0, 90.0] {
            let tiles = ForestMapBuilder::new(to_mercator(19.98, 49.25), EARTH_CIRCUMFERENCE_M, [0.0, 0.0], km * 766.0).wanted();
            assert!((1..=16).contains(&tiles.len()), "{km} km: {}", tiles.len());
        }
        assert_eq!(builder().wanted()[0][0], 12);
    }

    #[test]
    fn forest_stands_where_the_tiles_have_wood_and_not_in_its_clearings() {
        let mut b = builder();
        let (corner, side) = (b.corner, b.side);
        // The wood is a tile's middle, with a clearing in it: the same on every tile.
        for tile in b.wanted() {
            let wood = [[1024, 1024], [3072, 1024], [3072, 3072], [1024, 3072]];
            let clearing = [[1800, 1800], [1800, 2300], [2300, 2300], [2300, 1800]];
            assert!(b.build().is_none(), "not before the last tile");
            assert!(b.provide(tile, &landcover("wood", &[&wood, &clearing])));
        }
        let map = b.build().expect("a map");
        let [z, x, y] = b.tiles[0].0;
        let at = |px: f64, py: f64| {
            let world = f64::from(1u32 << z);
            let place = |tile: u32, p: f64, k: usize| ((f64::from(tile) + p / 4096.0) / world - corner[k]) / side;
            map.at(place(x, px, 0), place(y, py, 1))
        };
        assert_eq!([at(1400.0, 1400.0), at(2700.0, 1500.0), at(1400.0, 2700.0)], [1.0; 3], "in the wood");
        assert_eq!([at(2050.0, 2050.0), at(500.0, 2000.0), at(2000.0, 3500.0)], [0.0; 3], "in the clearing and round it");
        assert!((0.2..0.8).contains(&at(1024.0, 1500.0)), "its edge is soft: {}", at(1024.0, 1500.0));
        assert_eq!(ForestMap::from_bytes(map.bytes().to_vec()), Some(map));
    }

    #[test]
    fn land_mapped_without_wood_has_none_and_land_not_mapped_has_no_map() {
        let square = [[0, 0], [4096, 0], [4096, 4096], [0, 4096]];
        let (mut rock, mut blank) = (builder(), builder());
        for tile in rock.wanted() {
            assert!(rock.provide(tile, &landcover("rock", &[&square])));
            assert!(blank.provide(tile, if tile[1] % 2 == 0 { &[] } else { nothing() }));
        }
        assert!(rock.build().expect("a map").bytes().iter().all(|&d| d == 0));
        assert!(blank.build().is_none());
    }

    #[test]
    fn a_broken_tile_or_another_place_isnt_taken() {
        let mut b = builder();
        let tile = b.wanted()[0];
        assert!(!b.provide(tile, &[0x1a, 0xff]));
        assert!(!b.provide([12, 0, 0], nothing()));
        assert!(b.wanted().contains(&tile));
    }
}
