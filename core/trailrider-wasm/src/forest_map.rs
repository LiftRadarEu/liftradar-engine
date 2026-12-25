//! A ski day's forest from the map (core/trailrider-core/src/forest_map.rs): web/src/animation/forestMap.ts.

use crate::boundary::to_json;
use trailrider_core::forest_map;
use trailrider_core::towns;
use wasm_bindgen::prelude::*;

/// A day's forest being put together. Free it after.
#[wasm_bindgen]
pub struct ForestMap {
    builder: forest_map::ForestMapBuilder,
}

#[wasm_bindgen]
impl ForestMap {
    /// For the square `half` each way from `cx, cy`, in the units of a day's `origin` and `unit_m`.
    #[wasm_bindgen(constructor)]
    pub fn new(origin: &[f64], unit_m: f64, cx: f64, cy: f64, half: f64) -> Result<ForestMap, JsError> {
        let &[x, y] = origin else { return Err(JsError::new("an origin's x, y")) };
        Ok(ForestMap { builder: forest_map::ForestMapBuilder::new([x, y], unit_m, [cx, cy], half) })
    }

    /// The tiles it takes, from OpenFreeMap's TileJSON: `[z, x, y, url]` each, as JSON; none when it names none.
    pub fn tiles(&self, tilejson: &str) -> String {
        let template = towns::tile_template(tilejson);
        let tiles: Vec<(u32, u32, u32, String)> = template
            .iter()
            .flat_map(|template| self.builder.wanted().into_iter().map(|tile @ [z, x, y]| (z, x, y, towns::tile_url(template, tile))))
            .collect();
        to_json(&tiles)
    }

    /// A tile's protobuf, decompressed; false when it can't be read.
    pub fn provide(&mut self, z: u32, x: u32, y: u32, pbf: &[u8]) -> bool {
        self.builder.provide([z, x, y], pbf)
    }

    /// The map, for `scatterPines` and `AlpineLand.ofDay`; none without all its tiles, or where nobody mapped the land.
    pub fn build(&self) -> Option<Vec<u8>> {
        self.builder.build().map(|map| map.bytes().to_vec())
    }
}
