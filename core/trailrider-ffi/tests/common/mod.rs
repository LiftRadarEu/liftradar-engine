//! What the tests on real resorts share: the kept ski tiles (shared/fixtures/inputs/ski: Hintertux and Kasprowy)
//! and a resort's scene made of them, its land flat.

use trailrider_ffi::{ResortLoader, Scene, World};

/// A file of the kept ski tiles, by its URL.
pub fn served_ski(url: &str) -> String {
    let path = url.split("/ski/v1/").nth(1).expect("a ski tile URL").split('?').next().unwrap();
    std::fs::read_to_string(format!("../../shared/fixtures/inputs/ski/{path}")).unwrap_or_default()
}

/// A Terrarium tile of land at sea level.
pub fn flat_tile() -> Vec<u8> {
    [128u8, 0, 0, 255].repeat(256 * 256)
}

/// A resort's scene, the resorts `closed` closed (all their lifts).
pub fn resort(lr: &str, closed: &[&str]) -> std::sync::Arc<Scene> {
    resort_of(served_ski("https://tiles.liftradar.eu/ski/v1/resorts.geojson"), lr, closed)
}

/// As `resort`, the resort's outline in the text of a resorts.geojson, `resorts`.
pub fn resort_of(resorts: String, lr: &str, closed: &[&str]) -> std::sync::Arc<Scene> {
    let loader = ResortLoader::new(resorts, lr.to_owned()).expect("in the resorts.geojson");
    let meta: serde_json::Value = serde_json::from_str(&served_ski("https://tiles.liftradar.eu/ski/v1/meta.json")).unwrap();
    let tiles: Vec<String> = loader.ski_tile_urls("b".to_owned()).iter().map(|url| served_ski(url)).collect();
    loader.prepare(meta["attribution"].as_str().unwrap().to_owned(), tiles).expect("its tiles");
    loader.provide_status(Vec::new(), closed.iter().map(|&c| c.to_owned()).collect()).expect("prepared");
    while let Ok(wanted) = loader.height_tiles()
        && !wanted.is_empty()
    {
        for tile in wanted {
            loader.provide_height(tile.zoom, tile.x, tile.y, flat_tile());
        }
    }
    loader.scene(World::Realistic, "2026-01-15".to_owned(), 3600).expect("builds")
}
