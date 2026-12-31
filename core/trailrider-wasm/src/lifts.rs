//! The day's lifts (core/trailrider-core/src/lift_scene.rs): web/src/animation/lifts.ts.

use crate::boundary::{day_of, from_json, grid_of, place_out, to_json};
use serde::{Deserialize, Serialize};
use trailrider_core::lift_scene::{LiftStyle, Mark, Pylon, Station, StatusBall, status_ball};
use trailrider_core::ski::{LiftKind, Piste};
use wasm_bindgen::prelude::*;

/// The status ball over a station of a lift of this kind (its number: LiftKind): how far its foot is over the
/// station's, its radius, metres, and the metres a pixel closer than which it shrinks away (lift_scene::status_ball).
#[wasm_bindgen(js_name = statusBall)]
pub fn status_ball_of(kind: usize) -> Vec<f64> {
    let StatusBall { rise_m, radius_m, from_m } = status_ball(LiftKind::ALL[kind]);
    vec![rise_m, radius_m, from_m]
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LiftSettings {
    centre: [f64; 2],
    ground_scale: f64,
    day_start: f64,
    people: usize,
    /// A cartoon size unit, in metres (cartoonUnit): the lifts are look.json's.
    px_m: f64,
    /// The land's n, x0, y0, step.
    grid: [f64; 4],
    /// A resort on its own (LiftStyle): the cable along the ground, pylons this many metres apart,
    /// chairs at this many times their speed. A day's when left out.
    #[serde(default)]
    follow_ground: bool,
    #[serde(default)]
    pylon_m: Option<f64>,
    #[serde(default)]
    idle_rate: Option<f64>,
    /// Each lift as its variant (LiftStyle::variants: the realistic map); its kind's first when left out.
    #[serde(default)]
    variants: bool,
}

/// The day's lifts, and their cables as they run. Free it when the scene goes.
#[wasm_bindgen]
pub struct Lifts {
    pub(crate) lifts: trailrider_core::lift_scene::Lifts,
}

/// What `json` writes: each kind and variant with its chair count as `[name, variant, chairs]`.
#[derive(Serialize)]
struct LiftsOut<'a> {
    stations: &'a [Station],
    pylons: &'a [Pylon],
    kinds: Vec<(&'static str, u8, usize)>,
    /// A resort's marks: its lifts' ways off the land, its pistes' tunnels' portals.
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    marks: &'a [Mark],
    /// A resort's pistes as the snow shows them, when some go through tunnels.
    #[serde(rename = "openPistes", skip_serializing_if = "Option::is_none")]
    open_pistes: Option<&'a Vec<Piste>>,
}

/// The lifts of a day: its meta, its plan's samples, its heights, the land's heights (row by row),
/// and `settings` as JSON (LiftSettings).
#[wasm_bindgen(js_name = buildLifts)]
pub fn build_lifts(meta: &str, samples: &[f32], altitude: &[f32], land: Vec<f32>, settings: &str) -> Result<Lifts, JsError> {
    let day = day_of(meta, samples, altitude)?;
    let s: LiftSettings = from_json("lift settings", settings)?;
    let style = LiftStyle { follow_ground: s.follow_ground, pylon_m: s.pylon_m, idle_rate: s.idle_rate, variants: s.variants };
    let lifts = trailrider_core::lift_scene::Lifts::build_styled(
        &day.meta,
        &day.samples,
        &day.altitude,
        s.centre,
        s.ground_scale,
        grid_of(land, s.grid),
        s.day_start,
        s.px_m,
        s.people,
        style,
    );
    Ok(Lifts { lifts })
}

#[wasm_bindgen]
impl Lifts {
    /// The stations and pylons, with their kinds, a resort's marks and open pistes, and each kind's chair count, in the order the kinds first come, as JSON.
    pub fn json(&self) -> String {
        to_json(&LiftsOut {
            stations: &self.lifts.stations,
            pylons: &self.lifts.pylons,
            kinds: self.lifts.kinds().into_iter().map(|k| (k.kind.as_str(), k.variant, k.chairs)).collect(),
            marks: &self.lifts.marks,
            open_pistes: self.lifts.open_pistes.as_ref(),
        })
    }

    /// The cables: two points a piece, `x, y, z, 0` each.
    pub fn cables(&self) -> Vec<f32> {
        self.lifts.cable_segments.clone()
    }

    /// Whose each piece of `cables` is: its lift's index in the meta's resort_lifts, -1 for none (a lift
    /// ridden, a piste's tunnel).
    #[wasm_bindgen(js_name = cableLifts)]
    pub fn cable_lifts(&self) -> Vec<i32> {
        self.lifts.cable_lifts.iter().map(|lift| lift.map_or(-1, |k| k as i32)).collect()
    }

    /// Every lift's line, sampled, `x, y, z` each.
    pub fn paths(&self) -> Vec<f64> {
        self.lifts.paths().into_iter().flatten().collect()
    }

    /// Whether the lifts move in their status (LiftScene::show_status).
    #[wasm_bindgen(js_name = showStatus)]
    pub fn show_status(&mut self, shown: bool) {
        self.lifts.show_status(shown);
    }

    /// The chairs at replay time t: `x, y, z, yaw, pitch, occupied, kind (0 chair, 1 gondola, 2 T-bar), stretch (NaN for none)` each.
    #[wasm_bindgen(js_name = placeChairs)]
    pub fn place_chairs(&mut self, t: f64, watched: usize, sway_time: f64, skied: bool, dt: f64) -> Vec<f64> {
        self.lifts.place_chairs(t, watched, sway_time, skied, dt).iter().flat_map(|c| c.packed()).collect()
    }

    /// The lift `person` rides at replay time t (-1 for none), and how far up it.
    #[wasm_bindgen(js_name = riderAt)]
    pub fn rider_at(&self, t: f64, person: usize) -> Vec<f64> {
        let at = self.lifts.rider_at(t, person);
        vec![at.lift.map_or(-1.0, |l| l as f64), at.f]
    }

    /// Where `person` is on a lift at replay time t, `x, y, z`, and which way it goes; undefined off them.
    #[wasm_bindgen(js_name = riderPlace)]
    pub fn rider_place(&self, t: f64, person: usize) -> Option<Vec<f64>> {
        self.lifts.rider_place(t, person).map(|(at, heading)| place_out(at, heading))
    }
}
