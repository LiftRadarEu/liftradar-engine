//! A lift or piste picked by its line as the phones' map draws it, on Hintertux's kept tiles (shared/fixtures/inputs/
//! ski), its land flat.

mod common;

use common::{resort, served_ski};
use trailrider_ffi::{LatLon, PickedKind};

/// The Hintertux tile's lines of its lifts or runs (`kind`: "lifts" or "runs") with `name`, in degrees.
fn lines(kind: &str, name: &str) -> Vec<Vec<LatLon>> {
    let tile: serde_json::Value = serde_json::from_str(&served_ski("https://tiles.liftradar.eu/ski/v1/10/545/359.json")).unwrap();
    let found: Vec<Vec<LatLon>> = tile[kind]
        .as_array()
        .unwrap()
        .iter()
        .filter(|l| l["name"].as_str() == Some(name) && l["c"].is_array())
        .map(|l| l["c"].as_array().unwrap().iter().map(|p| LatLon { lat: p[1].as_f64().unwrap(), lon: p[0].as_f64().unwrap() }).collect())
        .collect();
    assert!(!found.is_empty(), "{name} in the tile's {kind}");
    found
}

#[test]
fn a_lift_is_picked_by_its_line_and_seen_in_the_middle() {
    let scene = resort("at/hintertux", &[]);
    let (w, h) = (400.0, 800.0);
    // Asked before the first frame, as a phone opening the view on it does: seen once it's drawn.
    let picked = scene.pick_line(PickedKind::Lift, lines("lifts", "Olperer 2"), 0.0).expect("a lift along it");
    assert_eq!((picked.kind, picked.name.as_deref()), (PickedKind::Lift, Some("Olperer 2")));
    assert!(!scene.picked_cables().is_empty(), "marked");
    for _ in 0..120 {
        scene.frame(1.0 / 30.0, w, h);
    }
    let middle = scene.pick(w / 2.0, h / 2.0, w, h).expect("the camera on it");
    assert_eq!(middle.name.as_deref(), Some("Olperer 2"));
}

#[test]
fn a_piste_is_picked_by_its_pieces_not_the_lift_along_it() {
    let scene = resort("at/hintertux", &[]);
    scene.frame(1.0 / 30.0, 400.0, 800.0);
    // Olperer 1 is a lift and a piste beside it: asked for the piste, the piste, its pieces marked. The map has it in
    // easy pieces (two lines, 1.5 km) and an intermediate one (1 km): the colour most of it is.
    let picked = scene.pick_line(PickedKind::Piste, lines("runs", "Olperer 1"), 200.0).expect("a piste along them");
    assert_eq!((picked.kind, picked.name.as_deref(), picked.reference.as_deref()), (PickedKind::Piste, Some("Olperer 1"), Some("9")));
    assert_eq!(picked.colour.as_deref(), Some("blue"));
    assert!(scene.picked_piste().is_some());
    assert!(scene.picked_cables().is_empty(), "no lift marked");
}

#[test]
fn a_lift_the_scene_draws_as_one_with_its_twin_marks_that_one_with_its_own_card() {
    let scene = resort("at/hintertux", &[]);
    scene.frame(1.0 / 30.0, 400.0, 800.0);
    let drawn = |name: &str| scene.route_lifts().iter().find(|l| l.name.as_deref() == Some(name)).map(|l| l.index);
    // Olperer 1 and 2, two T-bars ten metres apart, are one lift in the scene: Olperer 2. Asked for by Olperer 1's
    // line, Olperer 2 is marked, the card Olperer 1's.
    assert_eq!(drawn("Olperer 1"), None);
    let lift = scene.pick_line(PickedKind::Lift, lines("lifts", "Olperer 1"), 0.0).expect("the lift it's drawn as");
    assert_eq!((lift.name.as_deref(), lift.lift), (Some("Olperer 1"), drawn("Olperer 2")));
    assert!(!scene.picked_cables().is_empty(), "marked");
    // So are Fernerhaus and Gletscherbus 2, two gondolas side by side, twenty metres apart: each its own card.
    assert_eq!(drawn("Fernerhaus"), None);
    let lift = scene.pick_line(PickedKind::Lift, lines("lifts", "Fernerhaus"), 0.0).expect("the lift it's drawn as");
    assert_eq!((lift.name.as_deref(), lift.lift), (Some("Fernerhaus"), drawn("Gletscherbus 2")));
    let lift = scene.pick_line(PickedKind::Lift, lines("lifts", "Gletscherbus 2"), 0.0).expect("the lift");
    assert_eq!((lift.name.as_deref(), lift.lift), (Some("Gletscherbus 2"), drawn("Gletscherbus 2")));
    // Another, on its own: itself.
    let lift = scene.pick_line(PickedKind::Lift, lines("lifts", "Gletscherbus 3"), 0.0).expect("the lift");
    assert_eq!((lift.kind, lift.name.as_deref()), (PickedKind::Lift, Some("Gletscherbus 3")));
}

#[test]
fn a_lift_says_whether_it_has_a_bubble_and_heated_seats() {
    let scene = resort("at/hintertux", &[]);
    scene.frame(1.0 / 30.0, 400.0, 800.0);
    let comfort = |name: &str| {
        let lift = scene.pick_line(PickedKind::Lift, lines("lifts", name), 0.0).expect("the lift");
        (lift.seats, lift.bubble, lift.heating)
    };
    assert_eq!(comfort("Tuxerjoch"), (Some(4), true, true));
    // The map says it has neither.
    assert_eq!(comfort("Gletscherbus 3"), (Some(24), false, false));
}

#[test]
fn a_line_along_nothing_of_its_kind_picks_nothing() {
    let scene = resort("at/hintertux", &[]);
    scene.frame(1.0 / 30.0, 400.0, 800.0);
    let piste = scene.pick_line(PickedKind::Piste, lines("runs", "Olperer 1"), 0.0).expect("the piste");
    // Far off the land, and a lift's line asked as a piste where no piste runs along it.
    let away = vec![vec![LatLon { lat: 47.5, lon: 12.5 }, LatLon { lat: 47.51, lon: 12.51 }]];
    assert_eq!(scene.pick_line(PickedKind::Lift, away, 0.0), None);
    assert_eq!(scene.pick_line(PickedKind::Lift, Vec::new(), 0.0), None);
    assert!(scene.picked_piste().is_some(), "what was picked stays: {:?}", piste.name);
}
