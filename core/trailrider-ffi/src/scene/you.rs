//! The phone on a resort's land as a model, not a dot: a skier where it is, turned the way it moves; or,
//! riding a lift (`Network::on_lift`), its own cabin or chair, larger than the others, the lift's cable
//! running at the pace the phone's location says (its speed along the lift, else how far it went between
//! fixes, else the lift's own). Between fixes (a phone's come every second or two) it goes on at that pace,
//! eased, so it glides rather than jumps.

use super::{FOVY, ResortFrame, You, eye_of, uphill_yaw};
use std::collections::HashMap;
use std::f64::consts::PI;
use std::sync::{Mutex, OnceLock};
use trailrider_core::lift_scene::YouRide;
use trailrider_core::models::{self, FigurePose};

/// Moving at least this fast (metres a second), the phone's heading counts; slower it's noise.
const MOVING_MS: f64 = 1.0;
/// Slower than this on a lift, the lift has stopped.
const STOPPED_MS: f64 = 0.3;
/// After a fix, the phone goes on at its pace this long at most (seconds), then waits for the next.
const AHEAD_S: f64 = 6.0;
/// What's drawn closes on where the phone should be in about this long (seconds).
const EASE_S: f64 = 0.6;
/// The phone's cabin or chair at least this many pixels tall on the picture; its skier at least this
/// tall (the figures' shader grows it, models.wgsl).
const CABIN_PX: f64 = 34.0;
const SKIER_PX: f32 = 40.0;
/// ... the cabin no more than this many times its size.
const CABIN_MOST: f64 = 80.0;

/// The phone on a lift: its index among the resort's lifts, how far up it at the fix (0 to 1), its pace
/// (f a second; negative going down), and whether it goes down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct OnRide {
    lift: usize,
    f: f64,
    pace: f64,
    down: bool,
}

/// The phone as the land shows it: the last fix, and what's drawn, eased toward where the fix and its
/// pace put it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct YouState {
    /// The fix on the land (`x`, `z`), its velocity there when moving (metres a second), the scene's clock then.
    at: [f64; 2],
    velocity: Option<[f64; 2]>,
    since: f64,
    ride: Option<OnRide>,
    /// Drawn: on foot where and turned which way; on a lift how far up.
    shown_at: [f64; 2],
    yaw: f64,
    shown_f: f64,
}

/// A new fix: where the phone is and whether it's riding a lift, its pace there; what's drawn carried on
/// from `before` when it's still on foot, or on the same lift.
pub(super) fn fix(r: &ResortFrame, you: &You, before: Option<YouState>, now: f64) -> Option<YouState> {
    let [x, z] = r.on_land(you.lat, you.lon)?;
    let speed = you.speed_ms.filter(|s| s.is_finite() && *s >= 0.0);
    let moving = speed.is_none_or(|s| s >= MOVING_MS);
    let toward = you.heading_deg.filter(|_| moving).and_then(|h| r.toward(you.lat, you.lon, h));
    let (network, _) = r.network();
    let ride = network.on_lift([x, r.ground(x, z), z], toward).map(|on| {
        let sign = if on.down { -1.0 } else { 1.0 };
        let own = 1.0 / on.ride_s.max(1.0);
        let pace = match speed {
            Some(s) if s < STOPPED_MS => 0.0,
            Some(s) => s / on.flat_m.max(1.0),
            // How far it went since the last fix on this lift, when that's a lift's pace.
            None => before
                .and_then(|b| b.ride.filter(|p| p.lift == on.lift && p.down == on.down).map(|p| (p.f, now - b.since)))
                .filter(|&(_, dt)| dt > 0.5)
                .map(|(f, dt)| (on.f - f) / dt * sign)
                .filter(|&v| v > 0.0 && v < own * 3.0)
                .unwrap_or(own),
        };
        OnRide { lift: on.lift, f: on.f, pace: pace * sign, down: on.down }
    });
    let velocity = match (toward, speed) {
        (Some([dx, dz]), Some(s)) if s >= MOVING_MS => Some([dx * s, dz * s]),
        _ => None,
    };
    // Carried on: on foot as it was, or on the same lift the same way.
    let same = before.filter(|b| match (b.ride, ride) {
        (None, None) => true,
        (Some(a), Some(b)) => a.lift == b.lift && a.down == b.down,
        _ => false,
    });
    let yaw =
        velocity.map(|[vx, vz]| vx.atan2(vz)).or(before.map(|b| b.yaw)).or_else(|| uphill_yaw(|x, z| r.ground(x, z), x, z)).unwrap_or(0.0);
    Some(YouState {
        at: [x, z],
        velocity,
        since: now,
        ride,
        shown_at: same.map_or([x, z], |b| b.shown_at),
        yaw: same.map_or(yaw, |b| b.yaw),
        shown_f: same.map_or(ride.map_or(0.0, |p| p.f), |b| b.shown_f),
    })
}

/// `dt` seconds on, at `now`: what's drawn eased toward where the phone should be by now.
pub(super) fn advance(st: &mut YouState, dt: f64, now: f64) {
    let ahead = (now - st.since).clamp(0.0, AHEAD_S);
    let k = 1.0 - (-dt.max(0.0) / EASE_S).exp();
    match st.ride {
        Some(ride) => {
            let to = (ride.f + ride.pace * ahead).clamp(0.0, 1.0);
            st.shown_f += (to - st.shown_f) * k;
        }
        None => {
            let [vx, vz] = st.velocity.unwrap_or([0.0, 0.0]);
            let to = [st.at[0] + vx * ahead, st.at[1] + vz * ahead];
            st.shown_at = [st.shown_at[0] + (to[0] - st.shown_at[0]) * k, st.shown_at[1] + (to[1] - st.shown_at[1]) * k];
            if st.velocity.is_some() {
                let to = vx.atan2(vz);
                let turn = (to - st.yaw + PI).rem_euclid(2.0 * PI) - PI;
                st.yaw += turn * k;
            }
        }
    }
}

/// The lift ride for the scene's lifts (Lifts::set_you), when the phone is on one they draw.
pub(super) fn lift_ride(st: &YouState, lifts: &trailrider_core::lift_scene::Lifts) -> Option<YouRide> {
    let ride = st.ride?;
    Some(YouRide { lift: lifts.of_resort(ride.lift)?, f: st.shown_f, down: ride.down })
}

/// Whether the phone is on a lift.
pub(super) fn riding(st: &YouState) -> bool {
    st.ride.is_some()
}

/// A ridden lift mesh's shape, in model units (its vertices' heights): its top and bottom where nothing
/// stretches, and, on a T-bar, the skier on its strap (the vertices that stretch, models.wgsl), unstretched.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Shape {
    top: f64,
    bottom: f64,
    skier: Option<[f64; 2]>,
}

/// A mesh's shape, once for each.
fn shape(name: &str) -> Shape {
    static SHAPES: OnceLock<Mutex<HashMap<String, Shape>>> = OnceLock::new();
    let shapes = SHAPES.get_or_init(|| Mutex::new(HashMap::new()));
    let mut shapes = shapes.lock().unwrap_or_else(|e| e.into_inner());
    *shapes.entry(name.to_owned()).or_insert_with(|| {
        let unknown = Shape { top: 0.5, bottom: -0.5, skier: None };
        let Some(mesh) = models::mesh(name) else { return unknown };
        let span = |stretching: bool| {
            let ys = mesh.data.as_chunks::<16>().0.iter().filter(|v| (v[3] > 0.5) == stretching).map(|v| f64::from(v[1]));
            let (lo, hi) = ys.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), y| (lo.min(y), hi.max(y)));
            (hi > lo).then_some([lo, hi])
        };
        let Some([bottom, top]) = span(false) else { return unknown };
        Shape { top, bottom, skier: span(true) }
    })
}

/// The phone's cabin or chair `mesh` at `at` (where it hangs from the cable), drawn from the camera `view` on
/// a picture `h` pixels high (`unit`: metres a model unit; `stretch`: a T-bar's strap, model units): how many
/// times its size, and how many metres higher than `at`.
/// - A cabin or chair: CABIN_PX tall at least, grown upward rather than down into the snow; the more it's
///   grown, the nearer its floor to the cable, over it all but its own size.
/// - On a T-bar: its skier SKIER_PX tall at least, the walking one's size, its feet left on the snow.
pub(super) fn cabin(mesh: &str, at: [f64; 3], stretch: f64, view: &trailrider_core::camera::View, unit: f64, h: f64) -> (f64, f64) {
    let eye = eye_of(view);
    let far = (at[0] - eye[0]).hypot(at[1] - eye[1]).hypot(at[2] - eye[2]);
    let metres_per_px = far * 2.0 * (FOVY / 2.0).tan() / h.max(1.0);
    let px = |units: f64| units * unit / metres_per_px.max(1e-9);
    let shape = shape(mesh);
    match shape.skier {
        Some([feet, head]) => {
            let size = (f64::from(SKIER_PX) / px(head - feet).max(1e-9)).clamp(1.0, CABIN_MOST);
            // The feet, `feet - stretch` under the cable, stay where they are at its own size.
            (size, -(feet - stretch) * (size - 1.0) * unit)
        }
        None => {
            let size = (CABIN_PX / px(shape.top - shape.bottom).max(1e-9)).clamp(1.0, CABIN_MOST);
            // Its floor, `bottom * size` under the cable, raised to `bottom / size` under it.
            (size, -shape.bottom * (size - 1.0 / size) * unit)
        }
    }
}

/// The phone's skier: its instance (`x, y, z, yaw, r, g, b`, and how many pixels tall it is at least) and
/// its pose, on foot.
pub(super) fn skier(r: &ResortFrame, st: &YouState, jacket: [f64; 3], phase: f64) -> ([f32; 8], FigurePose) {
    let [x, z] = st.shown_at;
    let y = r.ground(x, z);
    // Tipped along the slope the way it faces, over a skier's few metres.
    let (sin, cos) = st.yaw.sin_cos();
    let reach = 3.0;
    let slope = (r.ground(x + sin * reach, z + cos * reach) - r.ground(x - sin * reach, z - cos * reach)).atan2(2.0 * reach);
    let moving = st.velocity.is_some();
    let pose = FigurePose { crouch: if moving { 0.4 } else { 0.15 }, lean: 0.0, turn: 0.0, slope: slope.clamp(-0.6, 0.6), phase };
    let instance = [x as f32, y as f32, z as f32, st.yaw as f32, jacket[0] as f32, jacket[1] as f32, jacket[2] as f32, SKIER_PX];
    (instance, pose)
}

#[cfg(test)]
mod tests {
    use super::*;
    use trailrider_core::camera::View;

    /// The camera `distance` metres from a cabin at the origin.
    fn from(distance: f64) -> View {
        View { target: [0.0, 0.0, 0.0], distance, yaw: 0.0, pitch: 0.5 }
    }

    #[test]
    fn a_grown_chair_rises_to_the_cable() {
        let unit = 0.3;
        let s = shape("riddenChair");
        // Close by, its own size, hanging as the others do.
        assert_eq!(cabin("riddenChair", [0.0; 3], 0.0, &from(30.0), unit, 800.0), (1.0, 0.0));
        // From afar, grown, and over the snow: its floor near the cable, not its size times under it.
        let (size, up) = cabin("riddenChair", [0.0; 3], 0.0, &from(4000.0), unit, 800.0);
        assert!(size > 5.0, "{size}");
        let floor = s.bottom * size * unit + up;
        assert!(floor < 0.0 && floor > s.bottom * unit, "floor {floor} m from the cable");
    }

    #[test]
    fn a_grown_t_bar_skier_stands_on_the_snow() {
        let unit = 0.3;
        let stretch = 12.0;
        let [feet, head] = shape("riddenTBar").skier.expect("a T-bar's skier stretches");
        let view = from(4000.0);
        let (size, up) = cabin("riddenTBar", [0.0; 3], stretch, &view, unit, 800.0);
        // Its feet where its own size has them, on the snow.
        let snow = (feet - stretch) * unit;
        assert!(((feet - stretch) * size * unit + up - snow).abs() < 1e-9);
        // As tall on the picture as the walking skier.
        let metres_per_px = 4000.0 * 2.0 * (FOVY / 2.0).tan() / 800.0;
        let px = (head - feet) * size * unit / metres_per_px;
        assert!((px - f64::from(SKIER_PX)).abs() < 0.5, "{px} px");
    }
}
