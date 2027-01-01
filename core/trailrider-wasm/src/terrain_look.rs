//! What the realistic map knows of the land (core/trailrider-core/src/terrain_look.rs):
//! web/src/animation/realistic.ts.

use trailrider_core::terrain_look::Looking;
use wasm_bindgen::prelude::*;

/// The realistic map's texture over the terrain square, `n` × `n` RGBA8: openness to the sky, hollows
/// close by and wider around, forest density. `heights` row by row over a square `size_m` metres a
/// side; `trees` as `x, z` pairs, metres from its middle, each making forest of the ground
/// `reach_m` round it (the realistic map's own reach if none).
#[wasm_bindgen(js_name = terrainLook)]
pub fn terrain_look(heights: &[f32], n: usize, size_m: f64, trees: &[f64], reach_m: Option<f64>) -> Vec<u8> {
    let trees: Vec<[f64; 2]> = trees.as_chunks::<2>().0.to_vec();
    trailrider_core::terrain_look::terrain_look(heights, n, size_m, &trees, reach_m)
}

/// `terrainLook` some rows at a time, for a page to draw between them. `take` it when `rows` says it's done.
#[wasm_bindgen]
pub struct TerrainLooking {
    heights: Vec<f32>,
    looking: Looking,
}

#[wasm_bindgen]
impl TerrainLooking {
    /// `cut_m`: only so much of the square, half of it each way, east and south; all of it without.
    #[wasm_bindgen(constructor)]
    pub fn new(heights: Vec<f32>, n: usize, size_m: f64, trees: &[f64], cut_m: Option<Vec<f64>>) -> Result<TerrainLooking, JsError> {
        if n < 2 || heights.len() != n * n {
            return Err(JsError::new("n by n heights"));
        }
        let looking = Looking::new(n, size_m, trees.as_chunks::<2>().0, None);
        let cut = cut_m.and_then(|cut| <[f64; 2]>::try_from(cut).ok());
        Ok(TerrainLooking { heights, looking: if let Some(cut) = cut { looking.within(cut) } else { looking } })
    }

    /// The next `count` rows; whether that was the last.
    pub fn rows(&mut self, count: usize) -> bool {
        self.looking.rows(&self.heights, count)
    }

    /// The texture; there's no more to do with this after.
    pub fn take(self) -> Vec<u8> {
        self.looking.out
    }
}

/// The realistic map's detail tile, repeating, RGBA8: smooth noise, its slope east and south, white
/// noise. `detailFrame` says how to read it.
#[wasm_bindgen(js_name = detailTexture)]
pub fn detail_texture() -> Vec<u8> {
    trailrider_core::terrain_look::detail_texture()
}

/// The detail tile's side in texels, its coarsest noise's cells across it, and how strongly its
/// slope moves g and b off 0.5.
#[wasm_bindgen(js_name = detailFrame)]
pub fn detail_frame() -> Vec<f64> {
    use trailrider_core::terrain_look::{DETAIL_CELLS, DETAIL_SIZE, DETAIL_SLOPE_GAIN};
    vec![DETAIL_SIZE as f64, DETAIL_CELLS as f64, DETAIL_SLOPE_GAIN]
}
