//! The alpine map through the phones' core: Hintertux on a made-up terrain pack, without the network.

mod common;

use common::{flat_tile, resort, served_ski};
use std::io::Write;
use std::sync::Arc;
use trailrider_ffi::{AlpinePace, AlpineQuality, LabelKind, LabelLayers, ResortLoader, Scene, World};

fn gzip(data: &[u8]) -> Vec<u8> {
    let mut out = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    out.write_all(data).unwrap();
    out.finish().unwrap()
}

/// Points a side of the pack, 20 m apart.
const N: usize = 401;
const HALF_M: f64 = 4000.0;

/// tools/alpine/pack.py's meta.json for a square round Hintertux: round a box that isn't its outline's of today, with the
/// margin that makes it HALF_M.
fn meta() -> String {
    let file = |name: &str| format!(r#"{{"file": "{name}", "n": {N}, "min": 1500, "bytes": 1000}}"#);
    format!(
        r#"{{"v": 1, "halfM": {HALF_M}, "marginM": 1725.3944, "box": [11.64, 47.05, 11.70, 47.09],
            "credits": [{{"text": "Mapterhorn", "url": "https://mapterhorn.com/attribution"}}],
            "heights": {{"20": {}}}, "cover": {{"20": {}}}}}"#,
        file("heights-20.1a2b.gz"),
        file("cover-20.3c4d.gz")
    )
}

/// Flat land at 1500 m with a step of 100 m in its middle row, as differences from the neighbours; forest everywhere.
fn files() -> [Vec<u8>; 2] {
    let mut heights = vec![0u8; N * N * 2];
    let step = 1000u16.to_le_bytes();
    let at = N / 2 * N;
    (heights[at], heights[N * N + at]) = (step[0], step[1]);
    let cover = (0..N * N * 4).map(|i| if i < N * N { 255 } else { 0 }).collect();
    [heights, cover]
}

fn loader() -> Arc<ResortLoader> {
    ResortLoader::new(served_ski("https://tiles.liftradar.eu/ski/v1/resorts.geojson"), "at/hintertux".into()).unwrap()
}

/// Prepared on its ski tiles; the scene once its elevation tiles, if it wants any, are in.
fn prepare(loader: &ResortLoader) {
    let tiles = loader.ski_tile_urls("b".into()).iter().map(|url| served_ski(url)).collect();
    loader.prepare(String::new(), tiles).unwrap();
}

fn scene(loader: &ResortLoader) -> Arc<Scene> {
    while let Some(tile) = loader.height_tiles().unwrap().first() {
        loader.provide_height(tile.zoom, tile.x, tile.y, flat_tile());
    }
    loader.scene(World::Realistic, "2026-01-15".into(), 3600).unwrap()
}

#[test]
fn a_resort_stands_on_its_terrain_pack() {
    let loader = loader();
    assert_eq!(loader.terrain_meta_url(), "https://terrain.liftradar.eu/terrain/v1/at/hintertux/meta.json");
    let wanted = loader.terrain_files(meta(), AlpineQuality::Low);
    assert_eq!(wanted[0].url, "https://terrain.liftradar.eu/terrain/v1/at/hintertux/heights-20.1a2b.gz");
    assert_eq!(wanted.iter().map(|f| f.bytes).sum::<u64>(), 2000);
    let [heights, cover] = files();
    assert!(!loader.provide_terrain("another.gz".into(), heights.clone()), "not one of its files");
    assert!(!loader.provide_terrain(wanted[0].name.clone(), gzip(&heights[1..])), "cut short");
    // One still zipped, one the phone's HTTP client has unzipped.
    assert!(loader.provide_terrain(wanted[0].name.clone(), gzip(&heights)));
    assert!(loader.provide_terrain(wanted[1].name.clone(), cover));
    prepare(&loader);
    assert!(loader.height_tiles().unwrap().is_empty(), "its land is the pack's");
    assert_eq!(loader.terrain_credits()[0].text, "Mapterhorn");

    let scene = scene(&loader);
    let terrain = scene.terrain();
    assert_eq!(terrain.n as usize, N);
    assert!((terrain.spacing - 20.0).abs() < 1e-3, "the pack's own square: {}", terrain.spacing);
    assert!(!scene.layers().iter().any(|l| l.mesh == "snowySpruce"), "its trees are the forest's");
    let alpine = scene.alpine().expect("a pack");
    let info = alpine.info();
    assert_eq!((info.quality, info.half_m, info.top, info.tree_base), (AlpineQuality::Low, 4000.0, 1600.0, 1500.0));
    assert_eq!(info.light_px, N as u32 - 1);
    assert_eq!(alpine.normals().iter().map(|l| l.n).collect::<Vec<_>>(), [401, 200, 100, 50, 25, 12, 6, 3, 1]);
    assert_eq!(alpine.cover().rgba.len(), N * N * 4);

    // What the first view shows: pieces of the land, and trees once it's close.
    scene.frame(0.016, 400.0, 800.0);
    for _ in 0..8 {
        scene.orbit_zoom(1.4);
    }
    let frame = scene.frame(0.016, 400.0, 800.0);
    let seen = alpine.seen(frame.view_proj_unit_depth, frame.eye, 1.0);
    assert_eq!(seen.pieces.len(), seen.counts.iter().sum::<u32>() as usize * 16);
    assert!(!seen.pieces.is_empty() && !seen.plots.is_empty());
    assert_eq!(seen.trees_m, 2200.0);
    let trees = alpine.plant(seen.plots[0].plot);
    assert!(!trees.is_empty() && trees.len().is_multiple_of(8));
    assert!(alpine.seen(Vec::new(), Vec::new(), 1.0).plots.is_empty());
    assert_eq!(alpine.piece_indices().len(), seen.counts.len());
}

#[test]
fn no_tree_stands_on_a_piste() {
    let loader = loader();
    for (file, data) in loader.terrain_files(meta(), AlpineQuality::Low).into_iter().zip(files()) {
        assert!(loader.provide_terrain(file.name, data));
    }
    prepare(&loader);
    let scene = scene(&loader);
    let alpine = scene.alpine().unwrap();
    let map = scene.pistes().unwrap();
    assert_eq!(map.size, 2048, "the quality's own");
    // The middles of the pistes' lines, in the trees' own u16s.
    let scale = 65535.0 / map.size as f32;
    let lines: Vec<[f32; 2]> =
        map.shapes.iter().filter(|s| !s.area).flat_map(|s| s.points.as_chunks::<2>().0.iter().map(|p| p.map(|v| v * scale))).collect();
    assert!(lines.len() > 100);
    let mut trees = 0;
    for plot in 0..200 {
        for t in alpine.plant(plot).as_chunks::<8>().0 {
            let [x, z] = [u16::from_le_bytes([t[0], t[1]]), u16::from_le_bytes([t[2], t[3]])].map(f32::from);
            trees += 1;
            // 4 m, in u16s of the 8 km.
            assert!(lines.iter().all(|l| (l[0] - x).hypot(l[1] - z) > 33.0), "a tree on a piste at {x}, {z}");
        }
    }
    assert!(trees > 10_000, "{trees}");
}

#[test]
fn a_newer_pack_is_read_beside_the_one_given() {
    let loader = loader();
    for (file, data) in loader.terrain_files(meta(), AlpineQuality::Low).into_iter().zip(files()) {
        assert!(loader.provide_terrain(file.name, data));
    }
    let beside = loader.afresh();
    assert_eq!(beside.terrain_meta_url(), loader.terrain_meta_url());
    assert!(beside.terrain_credits().is_empty(), "nothing given yet");
    let newer = beside.terrain_files(meta().replace("1a2b", "5e6f"), AlpineQuality::Low);
    assert!(beside.provide_terrain(newer[0].name.clone(), files()[0].clone()));
    assert!(!loader.provide_terrain(newer[0].name.clone(), files()[0].clone()), "not this pack's");
    prepare(&loader);
    assert!(loader.height_tiles().unwrap().is_empty(), "the pack given, whole");
}

#[test]
fn a_pack_not_all_there_is_as_none() {
    let half = loader();
    let wanted = half.terrain_files(meta(), AlpineQuality::Low);
    assert!(half.provide_terrain(wanted[0].name.clone(), files()[0].clone()));
    prepare(&half);
    assert!(!half.height_tiles().unwrap().is_empty(), "the elevation tiles, as without a pack");
    let (plain, half) = (resort("at/hintertux", &[]), scene(&half));
    assert!(half.alpine().is_none() && plain.alpine().is_none());
    assert_eq!(half.terrain().heights, plain.terrain().heights);
    let layers = |s: &Scene| s.layers().into_iter().map(|l| (l.mesh, l.instances)).collect::<Vec<_>>();
    assert!(layers(&half) == layers(&plain), "drawn as without one");
    // Not a pack: a server's page for a missing file.
    assert!(loader().terrain_files("<!doctype html>".into(), AlpineQuality::Low).is_empty());
}

#[test]
fn the_camera_stays_on_the_land_and_over_it() {
    let loader = loader();
    for (file, data) in loader.terrain_files(meta(), AlpineQuality::Low).into_iter().zip(files()) {
        loader.provide_terrain(file.name, data);
    }
    prepare(&loader);
    let scene = scene(&loader);
    scene.frame(0.016, 400.0, 800.0);
    for _ in 0..20 {
        scene.orbit_zoom(1.5);
        scene.orbit_tilt(-400.0);
        scene.orbit_pan(3000.0, 3000.0, 800.0);
        let eye = scene.frame(0.1, 400.0, 800.0).eye;
        // The land is at 1500 m, or 1600 on its south half.
        assert!(eye[1] > 1520.0, "{eye:?}");
    }
}

#[test]
fn slow_frames_draw_less() {
    let pace = AlpinePace::new();
    let found = (0..45).filter_map(|_| pace.frame(60.0)).next_back().unwrap();
    assert_eq!((found.frame_ms, found.detail, found.too_much), (60.0, 0.75, false));
}

/// A protobuf field of bytes: its number and what's in it.
fn field(number: u8, data: &[u8]) -> Vec<u8> {
    let mut out = vec![number << 3 | 2];
    let mut n = data.len();
    while n > 127 {
        out.push(n as u8 | 128);
        n >>= 7;
    }
    out.push(n as u8);
    out.extend(data);
    out
}

#[test]
fn a_hut_by_a_piste_has_its_mark_and_on_the_alpine_map_its_house() {
    // A vector tile whose `poi` layer has a restaurant in the middle of each cell of a grid over it.
    let mut features = Vec::new();
    for x in 1..16u32 {
        for y in 1..16u32 {
            let varint = |v: u32| if v < 128 { vec![v as u8] } else { vec![v as u8 | 128, (v >> 7) as u8] };
            let geometry = [vec![9], varint(x * 512), varint(y * 512)].concat();
            let tags = [0, 0, 1, 1];
            features.extend(field(2, &[field(2, &tags), vec![0x18, 1], field(4, &geometry)].concat()));
        }
    }
    let value = |s: &str| field(4, &field(1, s.as_bytes()));
    let layer = [
        field(1, b"poi"),
        features,
        field(3, b"subclass"),
        field(3, b"name"),
        value("restaurant"),
        value("Alm"),
        vec![0x28, 0x80, 0x20],
        vec![0x78, 2],
    ]
    .concat();
    let tile = field(3, &layer);
    let with_towns = |pack: bool| {
        let loader = loader();
        if pack {
            for (file, data) in loader.terrain_files(meta(), AlpineQuality::Low).into_iter().zip(files()) {
                loader.provide_terrain(file.name, data);
            }
        }
        prepare(&loader);
        let tilejson = r#"{"tiles": ["https://tiles.openfreemap.org/planet/1/{z}/{x}/{y}.pbf"]}"#;
        for t in loader.town_tiles(tilejson.into()).unwrap() {
            assert!(loader.provide_town(t.zoom, t.x, t.y, tile.clone()));
        }
        scene(&loader)
    };
    let foods = |scene: &Scene| {
        let mut found = Vec::new();
        for _ in 0..12 {
            scene.orbit_zoom(1.4);
            found.extend(scene.frame(0.016, 400.0, 800.0).labels.into_iter().filter(|l| l.kind == LabelKind::Food));
        }
        found
    };
    for pack in [true, false] {
        let scene = with_towns(pack);
        scene.frame(0.016, 400.0, 800.0);
        assert_eq!(scene.layers().iter().any(|l| l.mesh.starts_with("realHouse")), pack, "houses of their own on a pack only");
        assert!(foods(&scene).is_empty(), "off unless asked for");
        let scene = with_towns(pack);
        scene.frame(0.016, 400.0, 800.0);
        scene.set_labels(LabelLayers { places: false, lifts: false, pistes: false, food: true });
        let found = foods(&scene);
        assert!(found.iter().any(|l| l.name == "Alm") && found.iter().all(|l| l.food.as_deref() == Some("restaurant")), "{found:?}");
    }
}

#[test]
fn a_flight_ends_on_an_elongated_resorts_land() {
    let loader = loader();
    let cut = meta().replace(r#""marginM""#, r#""cutM": [4000, 2000], "marginM""#);
    for (file, data) in loader.terrain_files(cut, AlpineQuality::Low).into_iter().zip(files()) {
        assert!(loader.provide_terrain(file.name, data));
    }
    prepare(&loader);
    let scene = scene(&loader);
    let info = scene.alpine().unwrap().info();
    assert_eq!((info.half_m, info.cut_east_m, info.cut_south_m), (4000.0, 4000.0, 2000.0));
    let settles = || {
        for _ in 0..1000 {
            scene.frame(0.016, 400.0, 800.0);
        }
        scene.frame(0.016, 400.0, 800.0).still
    };
    // The box's middle is 47.07, 11.67; a degree of latitude 111 km.
    assert!(scene.orbit_look_at(47.07, 11.67) && settles());
    assert!(!scene.orbit_look_at(47.07 + 0.027, 11.67), "3 km north: in the square, not on the land");
    assert!(!scene.orbit_locate(47.07 + 0.027, 11.67));
    assert!(scene.orbit_look_at(47.07 + 0.0177, 11.67) && settles(), "at the very edge: as near as the camera goes");
}
