//! The way to a lift, through the phones' scene, on real resorts' tiles (shared/fixtures/inputs/ski:
//! Hintertux and Kasprowy), their land flat.

mod common;

use common::{resort, resort_of, served_ski};
use trailrider_ffi::{LegKind, ResortLoader, RouteFrom, RouteHardest, RouteKind, RouteLift, RouteOptions, RouteProblem, Scene};

/// The floats in bytes the core hands over.
fn floats(bytes: &[u8]) -> Vec<f32> {
    bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect()
}

const ANY: RouteOptions = RouteOptions { hardest: RouteHardest::Black, avoid_closed: false };

fn named<'a>(lifts: &'a [RouteLift], name: &str) -> &'a RouteLift {
    lifts.iter().find(|l| l.name.as_deref() == Some(name)).unwrap_or_else(|| panic!("{name} in {lifts:?}"))
}

#[test]
fn every_hintertux_lift_has_a_way_to_every_other() {
    let scene = resort("at/hintertux", &[]);
    let lifts = scene.route_lifts();
    assert!(lifts.len() > 15, "{}", lifts.len());
    for a in &lifts {
        for b in lifts.iter().filter(|b| b.index != a.index) {
            let answer = scene.route(RouteFrom::Lift { index: a.index }, b.index, ANY);
            assert!(answer.problem.is_none() && !answer.routes.is_empty(), "{:?} to {:?}: {:?}", a.name, b.name, answer.problem);
            let quickest = &answer.routes[0];
            assert_eq!(quickest.kind, RouteKind::Quickest);
            let mut kinds: Vec<RouteKind> = answer.routes.iter().map(|r| r.kind).collect();
            kinds.dedup();
            assert_eq!(kinds.len(), answer.routes.len(), "each kind once");
            assert!(quickest.time_s > 0.0 && quickest.legs.iter().all(|l| l.time_s >= 0.0 && l.length_m >= 0.0));
            let total: f64 = quickest.legs.iter().map(|l| l.time_s).sum();
            assert!((total - quickest.time_s).abs() < 1e-6);
            assert!(answer.routes.iter().all(|r| r.time_s >= quickest.time_s - 1e-6), "the quickest is quickest");
        }
    }
}

#[test]
fn down_from_the_glacier_the_way_the_pistes_go() {
    let scene = resort("at/hintertux", &[]);
    let lifts = scene.route_lifts();
    let (olperer, bus3) = (named(&lifts, "Olperer 2"), named(&lifts, "Gletscherbus 3"));
    let answer = scene.route(RouteFrom::Lift { index: olperer.index }, bus3.index, ANY);
    let quickest = &answer.routes[0];
    assert!(quickest.legs.iter().all(|l| l.kind != LegKind::Lift), "skied down, no lift: {:?}", quickest.legs);
    assert!(quickest.piste_m > 1000.0 && quickest.lifts == 0);
    assert_eq!(quickest.hardest.as_deref(), Some("red"));
    // The easiest way down keeps to the blue pistes.
    let easiest = answer.routes.iter().find(|r| r.kind == RouteKind::Easiest).expect("an easier way");
    assert_eq!(easiest.hardest.as_deref(), Some("blue"));
    assert!(easiest.time_s > quickest.time_s);
    // Asked for blue at most, every way keeps to it.
    let blue = scene.route(RouteFrom::Lift { index: olperer.index }, bus3.index, RouteOptions { hardest: RouteHardest::Blue, ..ANY });
    assert!(!blue.routes.is_empty());
    for route in &blue.routes {
        assert!(route.legs.iter().filter_map(|l| l.colour.as_deref()).all(|c| c == "blue" || c == "green"), "{route:?}");
    }
}

#[test]
fn up_from_the_valley_on_the_lifts() {
    let scene = resort("at/hintertux", &[]);
    let lifts = scene.route_lifts();
    let (baby, olperer) = (named(&lifts, "Babylift Hintertux"), named(&lifts, "Olperer 2"));
    let answer = scene.route(RouteFrom::Lift { index: baby.index }, olperer.index, ANY);
    let quickest = &answer.routes[0];
    assert!(quickest.lifts >= 3, "the Gletscherbus up: {:?}", quickest.legs);
    let ridden: Vec<&str> = quickest.legs.iter().filter(|l| l.kind == LegKind::Lift).filter_map(|l| l.name.as_deref()).collect();
    assert!(ridden.iter().any(|n| n.starts_with("Gletscherbus")), "{ridden:?}");
    assert!(quickest.legs.iter().filter(|l| l.kind == LegKind::Lift).all(|l| !l.down), "all ridden up");
}

#[test]
fn a_closed_resorts_lifts_are_left_out_when_asked() {
    let scene = resort("at/hintertux", &["at/hintertux"]);
    let lifts = scene.route_lifts();
    assert!(lifts.iter().all(|l| l.open == Some(false)), "every lift closed");
    let (olperer, bus3, baby) = (named(&lifts, "Olperer 2"), named(&lifts, "Gletscherbus 3"), named(&lifts, "Babylift Hintertux"));
    let avoid = RouteOptions { avoid_closed: true, ..ANY };
    // Down from the glacier on skis: there's a way without lifts.
    let down = scene.route(RouteFrom::Lift { index: olperer.index }, bus3.index, avoid);
    assert!(!down.routes.is_empty() && down.routes.iter().all(|r| r.lifts == 0), "{down:?}");
    // Up to it from the valley: none, unless closed lifts may be taken.
    let up = scene.route(RouteFrom::Lift { index: baby.index }, olperer.index, avoid);
    assert_eq!(up.problem, Some(RouteProblem::NoWay));
    assert!(up.routes.is_empty());
    let anyway = scene.route(RouteFrom::Lift { index: baby.index }, olperer.index, ANY);
    let lift = anyway.routes[0].legs.iter().find(|l| l.kind == LegKind::Lift).expect("a lift");
    assert_eq!(lift.open, Some(false), "its step says it's closed");
}

/// A point of a Hintertux piste, in degrees: the middle of the first easy one in the kept tiles.
fn on_a_hintertux_piste() -> (f64, f64) {
    let tile: serde_json::Value = serde_json::from_str(&served_ski("https://tiles.liftradar.eu/ski/v1/10/545/359.json")).unwrap();
    let run = tile["runs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["lr"] == "at/hintertux" && r["difficulty"] == "easy" && r["c"].as_array().is_some_and(|c| c.len() > 4))
        .expect("an easy piste");
    let c = run["c"].as_array().unwrap();
    let mid = &c[c.len() / 2];
    (mid[1].as_f64().unwrap(), mid[0].as_f64().unwrap())
}

#[test]
fn from_where_the_phone_is() {
    let scene = resort("at/hintertux", &[]);
    let lifts = scene.route_lifts();
    let target = named(&lifts, "8er Sommerberg");
    let (lat, lon) = on_a_hintertux_piste();
    let answer = scene.route(RouteFrom::Position { lat, lon, heading_deg: None }, target.index, ANY);
    assert!(answer.problem.is_none() && !answer.routes.is_empty(), "{answer:?}");
    assert_eq!(
        scene.route(RouteFrom::Position { lat: 48.21, lon: 16.37, heading_deg: None }, target.index, ANY).problem,
        Some(RouteProblem::OffTheLand),
        "Vienna"
    );
    assert_eq!(scene.route(RouteFrom::Lift { index: 999 }, target.index, ANY).problem, Some(RouteProblem::NoSuchLift));
    assert_eq!(scene.route(RouteFrom::Lift { index: 0 }, 999, ANY).problem, Some(RouteProblem::NoSuchLift));
}

/// A Hintertux lift's line in the kept tiles: its bottom and top, (lat, lon).
fn hintertux_lift(name: &str) -> ((f64, f64), (f64, f64)) {
    let tile: serde_json::Value = serde_json::from_str(&served_ski("https://tiles.liftradar.eu/ski/v1/10/545/359.json")).unwrap();
    let lift = tile["lifts"].as_array().unwrap().iter().find(|l| l["lr"] == "at/hintertux" && l["name"] == name).expect(name);
    let c = lift["c"].as_array().unwrap();
    let at = |p: &serde_json::Value| (p[1].as_f64().unwrap(), p[0].as_f64().unwrap());
    (at(&c[0]), at(&c[c.len() - 1]))
}

/// The heading (degrees from north) from `a` to `b`.
fn heading(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dn, de) = (b.0 - a.0, (b.1 - a.1) * a.0.to_radians().cos());
    de.atan2(dn).to_degrees()
}

#[test]
fn on_a_gondola_the_way_carries_on_up_it() {
    let scene = resort("at/hintertux", &[]);
    let lifts = scene.route_lifts();
    let target = named(&lifts, "Babylift Hintertux");
    let (bottom, top) = hintertux_lift("Gletscherbus 3");
    let mid = ((bottom.0 + top.0) / 2.0, (bottom.1 + top.1) / 2.0);
    let up = heading(bottom, top);
    for heading_deg in [None, Some(up)] {
        let answer = scene.route(RouteFrom::Position { lat: mid.0, lon: mid.1, heading_deg }, target.index, ANY);
        let first = &answer.routes.first().unwrap_or_else(|| panic!("{answer:?}")).legs[0];
        assert!(first.kind == LegKind::Lift && first.riding && !first.down, "{heading_deg:?}: {first:?}");
        assert_eq!(first.name.as_deref(), Some("Gletscherbus 3"));
        assert!(first.climb_m > 0.0 || first.length_m > 0.0, "the rest of the ride: {first:?}");
    }
    // Coming down in it (a gondola carries people down).
    let answer = scene.route(RouteFrom::Position { lat: mid.0, lon: mid.1, heading_deg: Some(up + 180.0) }, target.index, ANY);
    let first = &answer.routes[0].legs[0];
    assert!(first.riding && first.down, "{first:?}");
    // Across it, it's no ride.
    let answer = scene.route(RouteFrom::Position { lat: mid.0, lon: mid.1, heading_deg: Some(up + 90.0) }, target.index, ANY);
    assert!(answer.routes.first().is_none_or(|r| !r.legs[0].riding), "{answer:?}");
}

#[test]
fn skiing_down_under_a_chair_is_no_ride() {
    let scene = resort("at/hintertux", &[]);
    let lifts = scene.route_lifts();
    let target = named(&lifts, "Sommerberg");
    let (bottom, top) = hintertux_lift("Lärmstange 1");
    let mid = ((bottom.0 + top.0) / 2.0, (bottom.1 + top.1) / 2.0);
    let down = heading(top, bottom);
    let answer = scene.route(RouteFrom::Position { lat: mid.0, lon: mid.1, heading_deg: Some(down) }, target.index, ANY);
    assert!(answer.routes.first().is_none_or(|r| !r.legs[0].riding), "{answer:?}");
    let answer = scene.route(RouteFrom::Position { lat: mid.0, lon: mid.1, heading_deg: Some(heading(bottom, top)) }, target.index, ANY);
    let first = &answer.routes[0].legs[0];
    assert!(first.riding && first.name.as_deref() == Some("Lärmstange 1"), "up it: {first:?}");
}

#[test]
fn the_way_shown_is_marked_and_framed() {
    let scene = resort("at/hintertux", &[]);
    let lifts = scene.route_lifts();
    let (baby, olperer, bus3) = (named(&lifts, "Babylift Hintertux"), named(&lifts, "Olperer 2"), named(&lifts, "Gletscherbus 3"));
    let before = scene.frame(0.016, 400.0, 800.0);
    assert!(before.route_end.is_none(), "no way, no flag");
    let before = before.marked;
    assert!(!scene.orbit_frame_route(None, 0.0), "nothing shown yet");
    let answer = scene.route(RouteFrom::Lift { index: baby.index }, olperer.index, ANY);
    assert!(answer.routes[0].lifts > 0);
    assert!(scene.picked_cables().is_empty(), "found, not shown");
    scene.show_route(Some(0));
    let shown = scene.frame(0.016, 400.0, 800.0).marked;
    assert_ne!(shown, before, "showing it changes what's marked");
    let cables = floats(&scene.picked_cables());
    assert!(!cables.is_empty() && cables.len().is_multiple_of(8), "its lifts' cables");
    assert!(cables.iter().all(|v| v.is_finite()));

    // The camera glides to see it whole, above the phone's card (its bottom 300 pixels), or one of its
    // legs; the way's end on the picture for its flag.
    let eye = scene.frame(0.016, 400.0, 800.0).eye;
    assert!(scene.orbit_frame_route(None, 300.0));
    for _ in 0..240 {
        scene.frame(0.016, 400.0, 800.0);
    }
    let framed = scene.frame(0.016, 400.0, 800.0);
    assert_ne!(framed.eye, eye);
    let end = framed.route_end.expect("the way's end");
    assert!(end.in_view && end.y < 500.0, "above the card: {end:?}");
    assert!(scene.orbit_frame_route(Some(0), 300.0));
    assert!(!scene.orbit_frame_route(Some(999), 0.0));

    // Down from the glacier: its pistes marked on the land.
    scene.route(RouteFrom::Lift { index: olperer.index }, bus3.index, ANY);
    assert!(scene.picked_piste().is_none() && scene.picked_cables().is_empty(), "a new search unshows the last way");
    scene.show_route(Some(0));
    let mask = scene.picked_piste().expect("its pistes");
    assert_eq!(mask.size, 2048);
    // First the whole square green alone (the other pistes faded), then the way's pistes white over it.
    let (elsewhere, pistes) = mask.shapes.split_first().expect("shapes");
    assert!(elsewhere.area && elsewhere.fill == 0xFF00_FF00, "{elsewhere:?}");
    assert!(!pistes.is_empty() && pistes.iter().all(|s| !s.area && s.points.len() >= 4 && s.fill == 0xFFFF_FFFF));
    assert!(mask.shapes.iter().flat_map(|s| &s.points).all(|v| (-1.0..=2049.0).contains(v)), "on the land's square");

    // A tap's pick is marked instead while it's there; unpicked, the way is back.
    let taps: Vec<(f64, f64)> = (0..40).flat_map(|i| (0..80).map(move |j| (f64::from(i) * 10.0, f64::from(j) * 10.0))).collect();
    let tap = taps.iter().find(|&&(x, y)| scene.pick(x, y, 400.0, 800.0).is_some()).expect("something to tap");
    scene.pick(tap.0, tap.1, 400.0, 800.0);
    scene.unpick();
    assert!(scene.picked_piste().is_some(), "the way again");
    scene.show_route(None);
    assert!(scene.picked_piste().is_none() && scene.picked_cables().is_empty(), "unshown");
    scene.show_route(Some(9));
    assert!(scene.picked_piste().is_none() && scene.picked_cables().is_empty(), "no such way: nothing shown");
}

#[test]
fn kasprowy_from_goryczkowa_over_to_gasienicowa() {
    let scene = resort("pl/kasprowy-wierch", &[]);
    let lifts = scene.route_lifts();
    let gory = lifts.iter().find(|l| l.name.as_deref().is_some_and(|n| n.contains("Goryczkowa"))).expect("Goryczkowa");
    let gasie = lifts.iter().find(|l| l.name.as_deref().is_some_and(|n| n.contains("Gąsienicowa"))).expect("Gąsienicowa");
    let answer = scene.route(RouteFrom::Lift { index: gory.index }, gasie.index, ANY);
    let quickest = answer.routes.first().expect("a way");
    assert!(quickest.piste_m > 500.0, "{quickest:?}");
}

/// A resort's land on the phones from no finer elevation tiles than its grid keeps: zoom 13 in the Alps (~13 m
/// pixels for a ~20 m grid), a quarter of zoom 14's.
#[test]
fn a_resorts_land_from_the_tiles_its_grid_needs() {
    let resorts = served_ski("https://tiles.liftradar.eu/ski/v1/resorts.geojson");
    let loader = ResortLoader::new(resorts, "at/hintertux".to_owned()).expect("in the kept resorts.geojson");
    let meta: serde_json::Value = serde_json::from_str(&served_ski("https://tiles.liftradar.eu/ski/v1/meta.json")).unwrap();
    let tiles: Vec<String> = loader.ski_tile_urls("b".to_owned()).iter().map(|url| served_ski(url)).collect();
    loader.prepare(meta["attribution"].as_str().unwrap().to_owned(), tiles).expect("its tiles");
    let wanted = loader.height_tiles().expect("prepared");
    assert!(wanted.iter().all(|t| t.zoom == 13), "{:?}", wanted.iter().map(|t| t.zoom).collect::<Vec<_>>());
    assert!((4..=16).contains(&wanted.len()), "{} tiles", wanted.len());
}

/// The phone's own cabin among a frame's chairs: the one drawn larger (its size, the 7th float), where.
fn your_cabin(scene: &Scene) -> Option<[f32; 3]> {
    let frame = scene.frame(1.0 / 60.0, 400.0, 800.0);
    frame
        .chairs
        .iter()
        .flat_map(|layer| floats(&layer.instances).as_chunks::<8>().0.iter().map(|c| c.to_vec()).collect::<Vec<_>>())
        .find_map(|c| (c[6] > 1.0).then_some([c[0], c[1], c[2]]))
}

#[test]
fn the_phone_is_a_skier_on_the_snow_and_its_cabin_on_a_lift() {
    use trailrider_ffi::You;
    let scene = resort("at/hintertux", &[]);
    scene.frame(0.016, 400.0, 800.0);

    // On a piste: a skier there, no dot (only the ring), no cabin of its own.
    let (lat, lon) = on_a_hintertux_piste();
    scene.set_you(Some(You { lat, lon, accuracy_m: 10.0, heading_deg: None, speed_ms: None }));
    let frame = scene.frame(0.016, 400.0, 800.0);
    assert_eq!(frame.figures.len(), 32, "one skier");
    assert!(!frame.bones.is_empty());
    assert!(frame.you.unwrap().model);
    assert!(your_cabin(&scene).is_none());

    // Up the gondola at 6 m/s: in a cabin of its own, larger, going up at that pace.
    let (bottom, top) = hintertux_lift("Gletscherbus 3");
    let mid = ((bottom.0 + top.0) / 2.0, (bottom.1 + top.1) / 2.0);
    let up = heading(bottom, top);
    scene.set_you(Some(You { lat: mid.0, lon: mid.1, accuracy_m: 10.0, heading_deg: Some(up), speed_ms: Some(6.0) }));
    let frame = scene.frame(0.016, 400.0, 800.0);
    assert!(frame.figures.is_empty(), "no skier: in the cabin");
    assert!(frame.you.unwrap().model);
    for _ in 0..120 {
        your_cabin(&scene);
    }
    let a = your_cabin(&scene).expect("its cabin");
    for _ in 0..59 {
        your_cabin(&scene);
    }
    let b = your_cabin(&scene).expect("its cabin");
    let moved = (b[0] - a[0]).hypot(b[2] - a[2]);
    assert!((4.5..7.5).contains(&moved), "about 6 m in a second on the flat: {moved}");

    // The lift stopped (the phone still): the cabin waits.
    scene.set_you(Some(You { lat: mid.0, lon: mid.1, accuracy_m: 10.0, heading_deg: None, speed_ms: Some(0.0) }));
    for _ in 0..120 {
        your_cabin(&scene);
    }
    let a = your_cabin(&scene).expect("its cabin");
    for _ in 0..59 {
        your_cabin(&scene);
    }
    let b = your_cabin(&scene).expect("its cabin");
    assert!((b[0] - a[0]).hypot(b[2] - a[2]) < 0.5, "still: {a:?} {b:?}");

    scene.set_you(None);
    let frame = scene.frame(0.016, 400.0, 800.0);
    assert!(frame.figures.is_empty() && frame.you.is_none() && your_cabin(&scene).is_none());
}

/// Metres between two points in degrees, near enough on a resort's few kilometres.
fn metres(a: &trailrider_ffi::LatLon, b: &trailrider_ffi::LatLon) -> f64 {
    let k = 111_320.0;
    ((a.lat - b.lat) * k).hypot((a.lon - b.lon) * k * a.lat.to_radians().cos())
}

/// The longest walk the core takes into the leg beside it (its SHORT_WALK_M), with room.
const WALKS_M: f64 = 60.0;

#[test]
fn each_leg_runs_on_from_the_last_in_degrees() {
    let scene = resort("at/hintertux", &[]);
    let lifts = scene.route_lifts();
    let (baby, olperer, bus3) = (named(&lifts, "Babylift Hintertux"), named(&lifts, "Olperer 2"), named(&lifts, "Gletscherbus 3"));
    for (from, to) in [(baby, olperer), (olperer, bus3)] {
        let answer = scene.route(RouteFrom::Lift { index: from.index }, to.index, ANY);
        for route in &answer.routes {
            for leg in &route.legs {
                assert!(leg.line.len() >= 2 || leg.length_m < 1.0, "{leg:?}");
                // Hintertux, in the Zillertal.
                assert!(leg.line.iter().all(|p| (47.0..47.2).contains(&p.lat) && (11.6..11.8).contains(&p.lon)), "{:?}", leg.line);
                // Thinned, but not cut short: along it about as long as the leg (on the flat, so a little less), and the
                // short walks the leg took in (their time counted in it, not their metres) a little more.
                let along: f64 = leg.line.windows(2).map(|w| metres(&w[0], &w[1])).sum();
                assert!(
                    along <= leg.length_m * 1.02 + 2.0 * WALKS_M && along >= leg.length_m * 0.6 - 1.0,
                    "{along} of {} {leg:?}",
                    leg.length_m
                );
            }
            for pair in route.legs.windows(2) {
                let (end, start) = (pair[0].line.last(), pair[1].line.first());
                if let (Some(end), Some(start)) = (end, start) {
                    assert!(metres(end, start) < 20.0, "{} m between {:?} and {:?}", metres(end, start), pair[0].name, pair[1].name);
                }
            }
        }
    }
}

/// The Penkenbahn in Mayrhofen (in Hintertux's tile) turns at its middle station, 74 m off the straight line between
/// its ends: its leg goes through it, and a phone there is riding it.
#[test]
fn a_bent_gondolas_leg_passes_its_angle_station() {
    let resorts = serde_json::json!({ "type": "FeatureCollection", "features": [{
        "type": "Feature",
        "properties": { "id": "at/mayrhofen" },
        "geometry": { "type": "MultiPolygon", "coordinates": [[[
            [11.825, 47.160], [11.865, 47.160], [11.865, 47.178], [11.825, 47.178], [11.825, 47.160]
        ]]] },
    }] });
    let scene = resort_of(resorts.to_string(), "at/mayrhofen", &[]);
    let lifts = scene.route_lifts();
    let penken = named(&lifts, "Penkenbahn");
    let at = |lat, lon| trailrider_ffi::LatLon { lat, lon };
    let (bottom, angle, top) = (at(47.16342, 11.86064), at(47.16923, 11.8475), at(47.17545, 11.82934));

    // From its top to its own bottom station: down in it.
    let answer = scene.route(RouteFrom::Lift { index: penken.index }, penken.index, ANY);
    let leg = answer.routes[0].legs.iter().find(|l| l.lift == Some(penken.index)).unwrap_or_else(|| panic!("{answer:?}"));
    assert!(leg.down);
    let near = |p| leg.line.iter().map(|q| metres(q, p)).fold(f64::INFINITY, f64::min);
    for p in [&bottom, &angle, &top] {
        assert!(near(p) < 2.0, "{} m off {p:?}", near(p));
    }
    assert_eq!(leg.length_m, penken.length_m, "as long as the map has it");

    // Just above the angle station, going up: riding it, though 60 m and more off the straight line.
    let above = at(angle.lat + (top.lat - angle.lat) * 0.05, angle.lon + (top.lon - angle.lon) * 0.05);
    let up = heading((angle.lat, angle.lon), (top.lat, top.lon));
    let answer = scene.route(RouteFrom::Position { lat: above.lat, lon: above.lon, heading_deg: Some(up) }, penken.index, ANY);
    let first = &answer.routes.first().unwrap_or_else(|| panic!("{answer:?}")).legs[0];
    assert!(first.riding && !first.down && first.lift == Some(penken.index), "{first:?}");
}
