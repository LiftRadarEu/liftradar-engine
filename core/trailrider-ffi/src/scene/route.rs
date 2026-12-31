//! The way to a lift in a resort's view (the phones' "Route to a lift"; trailrider_core::ski::route):
//! the lifts to choose from, the ways found to one, from where the phone is or from a lift's top, and
//! the one shown marked on the land as a picked lift or piste is (`picked_cables`, `picked_piste`), the
//! camera framing it.

use super::{Fly, LABEL_STEPS, LatLon, Live, PICKED_PX, PisteMap, PisteShape, ResortFrame, Scene, eye_of, nearest_turn};
use crate::look;
use trailrider_core::camera::{View, fit_distance, view_projection};
use trailrider_core::ski::{self, LegWhat, NetLift, NetWay, Network, PisteColour, RouteError, RouteStart};

/// A lift a way can go to, as the list to choose from shows it.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RouteLift {
    /// Its index: what `route` takes.
    pub index: u32,
    pub name: Option<String>,
    /// Its number on the signs.
    pub reference: Option<String>,
    /// Its type as the map has it: chair_lift, gondola, cable_car, platter, t-bar…
    pub lift_type: Option<String>,
    /// Runs (true), doesn't (false), or nothing says (the details files').
    pub open: Option<bool>,
    /// Open only as in preparation (`open` true): a way takes it, but it may not run yet; say to check that it does.
    pub preparation: bool,
    pub length_m: f64,
    pub rise_m: Option<f64>,
}

/// Where a way starts.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum RouteFrom {
    /// Where the phone is, in degrees, and, while it moves (a metre a second or so), its heading: degrees
    /// clockwise from north, as the phones' locations give it. Over a lift's line, moving up it, the way
    /// starts with the rest of that ride ("Stay on to the top"), not down the piste under it; with no
    /// heading, over a gondola's line (or a chair's well away from the pistes) too.
    Position { lat: f64, lon: f64, heading_deg: Option<f64> },
    /// The top of a lift (its RouteLift index).
    Lift { index: u32 },
}

/// The hardest pistes a way may ski.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RouteHardest {
    Blue,
    Red,
    Black,
}

/// What a way may take.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct RouteOptions {
    pub hardest: RouteHardest,
    /// Leaves out the lifts and pistes the details files say are closed; those in preparation it takes, and a
    /// closed resort's pistes, still the way down.
    pub avoid_closed: bool,
}

/// The kinds of way offered, in the order `route` gives them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RouteKind {
    Quickest,
    FewerLifts,
    Easiest,
}

/// What a leg of a way is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum LegKind {
    Lift,
    Piste,
    Walk,
    /// Down across the snow to the next leg's piste (its name, number and colour here too).
    SkiTo,
}

/// A leg of a way, as its step in the list says it.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RouteLeg {
    pub kind: LegKind,
    /// A lift's: its RouteLift index, and whether it's ridden down (a gondola's).
    pub lift: Option<u32>,
    pub down: bool,
    pub name: Option<String>,
    pub reference: Option<String>,
    pub lift_type: Option<String>,
    /// A piste's colour: green, blue, red, black.
    pub colour: Option<String>,
    /// A lift's: runs, doesn't, or nothing says.
    pub open: Option<bool>,
    /// A lift's: open only as in preparation (`open` true): it may not run yet; say to check that it does.
    pub preparation: bool,
    /// A lift's: the phone is on it already, the way's first leg the rest of the ride (its length, climb
    /// and time from where the phone is): "Stay on to the top" (or the bottom, `down`).
    pub riding: bool,
    pub length_m: f64,
    /// Up (or down, negative), metres.
    pub climb_m: f64,
    pub time_s: f64,
    /// Where it runs, in degrees, the way it's gone: its ends, and a point every [LINE_STEP_M] or so between (a
    /// lift's line, a piste's, a walk's two ends). For following the way away from the scene (a watch); each leg
    /// starts where the last one ended, within the network's joins. Empty by default, so the apps' own legs (their
    /// tests') are made as before.
    #[uniffi(default)]
    pub line: Vec<LatLon>,
}

/// A leg's `line`, a point about this often, metres on the flat: enough to follow a piste's bends.
const LINE_STEP_M: f64 = 20.0;

/// A leg's line in the scene (x, height, z) as `RouteLeg.line`: thinned to [LINE_STEP_M], its ends kept, in degrees.
fn line_of(r: &ResortFrame, line: &[ski::P3]) -> Vec<LatLon> {
    let mut kept: Vec<ski::P3> = Vec::with_capacity(line.len());
    for (k, p) in line.iter().enumerate() {
        let last = k + 1 == line.len();
        if let Some(q) = kept.last()
            && !last
            && (p[0] - q[0]).hypot(p[2] - q[2]) < LINE_STEP_M
        {
            continue;
        }
        kept.push(*p);
    }
    kept.iter()
        .map(|p| {
            let [lon, lat] = r.square.degrees([p[0], p[2]]);
            LatLon { lat, lon }
        })
        .collect()
}

/// A way to a lift's bottom station.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RouteWay {
    pub kind: RouteKind,
    pub legs: Vec<RouteLeg>,
    pub time_s: f64,
    /// Metres of piste skied, and lifts ridden.
    pub piste_m: f64,
    pub lifts: u32,
    /// The hardest colour skied; none with no piste.
    pub hardest: Option<String>,
    /// Whether it rides a lift in preparation (a leg's `preparation`): say over it to check that those run.
    pub preparation: bool,
}

/// Why there's no way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RouteProblem {
    /// The phone is on the land but not near its pistes or lifts.
    NotOnSlopes,
    /// The phone isn't on the resort's land.
    OffTheLand,
    /// None with these options.
    NoWay,
    /// A lift the resort doesn't have (or not a resort on its own).
    NoSuchLift,
}

/// The ways found, the quickest first, or why there are none.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RouteAnswer {
    pub routes: Vec<RouteWay>,
    pub problem: Option<RouteProblem>,
}

/// The shown way's mask off its pistes (ARGB): green alone, which the land's shader takes as "another
/// piste than the way's", faded. A picked piste's mask is white on black: nothing faded.
const ROUTE_ELSEWHERE: u32 = 0xFF00_FF00;

/// A walk's line drawn this high over the snow, as a lift's cable is drawn over it.
const WALK_UP_M: f64 = 2.0;

impl ResortFrame {
    /// A heading at a place (degrees clockwise from north, as the phones' locations give it) as a way over
    /// the land, `x`, `z`, a unit; none off the land.
    pub(super) fn toward(&self, lat: f64, lon: f64, heading_deg: f64) -> Option<[f64; 2]> {
        if !heading_deg.is_finite() {
            return None;
        }
        let [x, z] = self.on_land(lat, lon)?;
        let (sin, cos) = heading_deg.to_radians().sin_cos();
        let step = 1e-4;
        let [ax, az] = self.on_land(lat + cos * step, lon + sin * step / lat.to_radians().cos().max(0.01))?;
        let (dx, dz) = (ax - x, az - z);
        let n = dx.hypot(dz);
        (n > 1e-9).then(|| [dx / n, dz / n])
    }

    /// The network of the resort's lifts and its pistes drawn as lines, made once.
    pub(super) fn network(&self) -> &(Network, Vec<usize>) {
        self.network.get_or_init(|| {
            let lifts = self
                .lift_tracks
                .iter()
                .enumerate()
                .map(|(k, line)| {
                    let on_ground = |p: &[f64; 3]| [p[0], self.ground(p[0], p[2]), p[2]];
                    let (_, info) = &self.lifts[k];
                    NetLift {
                        bottom: line.first().map_or([0.0; 3], on_ground),
                        top: line.last().map_or([0.0; 3], on_ground),
                        line: line.iter().map(on_ground).collect(),
                        kind: self.lift_kinds[k],
                        length_m: info.length_m,
                        duration_s: info.duration_s,
                        open: self.lift_open[k],
                    }
                })
                .collect();
            let closed = ski::closed_pistes(&self.piste_shapes);
            let (ways, pistes): (Vec<NetWay>, Vec<usize>) = self
                .piste_lines
                .iter()
                .enumerate()
                .filter_map(|(k, line)| {
                    let line = line.as_ref().filter(|l| l.len() >= 2)?;
                    let (colour, info) = &self.pistes[k];
                    if *colour == PisteColour::Park {
                        return None; // jumps and rails are no way anywhere
                    }
                    Some((
                        NetWay {
                            line: line.clone(),
                            colour: *colour,
                            name: info.name.clone(),
                            reference: info.reference.clone(),
                            closed: closed[k],
                        },
                        k,
                    ))
                })
                .unzip();
            (Network::build(lifts, ways), pistes)
        })
    }
}

fn kind_of(kind: ski::RouteKind) -> RouteKind {
    match kind {
        ski::RouteKind::Quickest => RouteKind::Quickest,
        ski::RouteKind::FewerLifts => RouteKind::FewerLifts,
        ski::RouteKind::Easiest => RouteKind::Easiest,
    }
}

/// The whole way framed this much further back than it just fits.
const WHOLE_ROOM: f64 = 1.15;
/// A way whose spread across is more than this share of its spread along is about as wide as long: no
/// turn makes it fit better, so the camera keeps its own.
const ROUND_WAY: f64 = 0.6;
/// A way rising or falling less than this along its length (metres a metre) is level: the camera then
/// stands at its start.
const LEVEL_WAY: f64 = 0.02;

/// The camera's yaw (as `View`'s: its side of the target, `x` = sin, `z` = cos) that has a way's points,
/// in order from its start, lie along the picture's height: along the line they spread most on, the
/// camera at the lower end looking up the land (a slope is seen whole from below, not from over its
/// brow), or at its start when the way is level. None when the way is about as wide as it is long.
fn whole_way_yaw(points: &[[f64; 3]]) -> Option<f64> {
    let n = points.len() as f64;
    if points.len() < 2 {
        return None;
    }
    let [cx, cy, cz] = points.iter().fold([0.0; 3], |s, p| [s[0] + p[0] / n, s[1] + p[1] / n, s[2] + p[2] / n]);
    let (mut xx, mut zz, mut xz) = (0.0, 0.0, 0.0);
    for p in points {
        let (dx, dz) = (p[0] - cx, p[2] - cz);
        xx += dx * dx;
        zz += dz * dz;
        xz += dx * dz;
    }
    // The spreads along and across the line the points spread most on (the covariance's eigenvalues).
    let (mid, half) = ((xx + zz) / 2.0, ((xx - zz) / 2.0).hypot(xz));
    let (along, across) = (mid + half, mid - half);
    if along <= 0.0 || across > along * ROUND_WAY * ROUND_WAY {
        return None;
    }
    let angle = 0.5 * (2.0 * xz).atan2(xx - zz);
    let axis = [angle.cos(), angle.sin()];
    // How the land rises along the line: the heights' slope over where each point is along it.
    let (mut tt, mut ty) = (0.0, 0.0);
    for p in points {
        let t = (p[0] - cx) * axis[0] + (p[2] - cz) * axis[1];
        tt += t * t;
        ty += t * (p[1] - cy);
    }
    let rise = ty / tt;
    let side = if rise.abs() >= LEVEL_WAY {
        -rise.signum()
    } else {
        let (a, b) = (points[0], points[points.len() - 1]);
        let start = (a[0] - b[0]) * axis[0] + (a[2] - b[2]) * axis[1];
        if start >= 0.0 { 1.0 } else { -1.0 }
    };
    Some((side * axis[0]).atan2(side * axis[1]))
}
/// A way spreading this far over the land (metres, corner to corner) or less is framed from the camera's
/// own height; one spreading LONG_WAY_M or more from TOP_PITCH, more from above, so its far end isn't
/// lost behind the land or foreshortened to a line; between, in between.
const SHORT_WAY_M: f64 = 700.0;
const LONG_WAY_M: f64 = 2500.0;
const TOP_PITCH: f64 = 1.05;

/// How far over the land the camera frames a whole way spreading `spread_m` (corner to corner), as it
/// is at `pitch` (the resort's at `least`): tipped further over for a longer way, never less.
fn whole_way_pitch(spread_m: f64, pitch: f64, least: f64) -> f64 {
    let t = ((spread_m - SHORT_WAY_M) / (LONG_WAY_M - SHORT_WAY_M)).clamp(0.0, 1.0);
    let t = t * t * (3.0 - 2.0 * t);
    pitch.max(least + (TOP_PITCH - least) * t)
}

/// The flag at the way's end stands on the ground: its foot this far over it, so the snow doesn't hide it.
const END_RISE_M: f64 = 1.0;

/// Where the shown way ends (its lift's bottom station) on the picture, for the phone's flag there.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct RouteEndOnScreen {
    /// Density-independent pixels, as `frame`'s size: the flag's foot.
    pub x: f32,
    pub y: f32,
    /// On the picture, and the land not in front of it.
    pub in_view: bool,
    pub hidden: bool,
}

/// The shown way's end on the picture; none with no way shown, or the end behind the camera.
pub(super) fn route_end_on_screen(r: &ResortFrame, live: &Live, view: &View, w: f64, h: f64) -> Option<RouteEndOnScreen> {
    let route = live.shown_route.and_then(|k| live.routes.get(k))?;
    let end = route.legs.last()?.line.last()?;
    let p = [end[0], r.ground(end[0], end[2]) + END_RISE_M, end[2]];
    let m = view_projection(view, w / h);
    let cw = m[3] * p[0] + m[7] * p[1] + m[11] * p[2] + m[15];
    if cw <= 1e-6 {
        return None;
    }
    let sx = ((m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12]) / cw + 1.0) / 2.0 * w;
    let sy = (1.0 - (m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13]) / cw) / 2.0 * h;
    let eye = eye_of(view);
    let hidden = (1..LABEL_STEPS).any(|k| {
        let t = f64::from(k) / f64::from(LABEL_STEPS);
        let q = [p[0] + (eye[0] - p[0]) * t, p[1] + (eye[1] - p[1]) * t, p[2] + (eye[2] - p[2]) * t];
        r.ground(q[0], q[2]) > q[1] + END_RISE_M
    });
    let in_view = (0.0..=w).contains(&sx) && (0.0..=h).contains(&sy);
    Some(RouteEndOnScreen { x: sx as f32, y: sy as f32, in_view, hidden })
}

/// A way found, as the phone shows it.
fn route_of(r: &ResortFrame, ways: &[NetWay], route: &ski::Route) -> RouteWay {
    let mut piste_m = 0.0;
    let mut lifts = 0;
    let mut hardest: Option<PisteColour> = None;
    let legs: Vec<RouteLeg> = route
        .legs
        .iter()
        .enumerate()
        .map(|(k, leg)| {
            let base = RouteLeg {
                kind: LegKind::Walk,
                lift: None,
                down: false,
                name: None,
                reference: None,
                lift_type: None,
                colour: None,
                open: None,
                preparation: false,
                riding: leg.riding,
                length_m: leg.length_m,
                climb_m: leg.climb_m,
                time_s: leg.time_s,
                line: line_of(r, &leg.line),
            };
            match &leg.what {
                LegWhat::Lift { lift, down } => {
                    lifts += 1;
                    let (facts, info) = &r.lifts[*lift];
                    RouteLeg {
                        kind: LegKind::Lift,
                        lift: Some(*lift as u32),
                        down: *down,
                        name: info.name.clone(),
                        reference: info.reference.clone(),
                        lift_type: facts.lift_type.clone(),
                        open: r.lift_open[*lift],
                        preparation: r.lift_preparation[*lift],
                        ..base
                    }
                }
                LegWhat::Piste { ways: of } => {
                    piste_m += leg.length_m;
                    let way = &ways[of[0]];
                    if hardest.is_none_or(|h| way.colour.hardness() > h.hardness()) {
                        hardest = Some(way.colour);
                    }
                    RouteLeg {
                        kind: LegKind::Piste,
                        name: way.name.clone(),
                        reference: way.reference.clone(),
                        colour: Some(way.colour.as_str().to_owned()),
                        ..base
                    }
                }
                LegWhat::Walk => match route.legs.get(k + 1).map(|next| &next.what) {
                    Some(LegWhat::Piste { ways: of }) if leg.skied_across() => {
                        let way = &ways[of[0]];
                        RouteLeg {
                            kind: LegKind::SkiTo,
                            name: way.name.clone(),
                            reference: way.reference.clone(),
                            colour: Some(way.colour.as_str().to_owned()),
                            ..base
                        }
                    }
                    _ => base,
                },
            }
        })
        .collect();
    let preparation = legs.iter().any(|leg| leg.preparation);
    RouteWay {
        kind: kind_of(route.kind),
        legs,
        time_s: route.time_s,
        piste_m,
        lifts,
        hardest: hardest.map(|c| c.as_str().to_owned()),
        preparation,
    }
}

/// The shown way's pistes as a mask over the land, as `picked_piste`'s: each piste leg's line, a little
/// wider than painted, white, so the land's shader draws the pistes there in their colours in full and
/// lit; everywhere else green alone, so it fades the other pistes, for the way to stand out.
pub(super) fn route_mask(r: &ResortFrame, route: &ski::Route) -> Option<PisteMap> {
    let px = PICKED_PX / (2.0 * r.half);
    let width = ((look::number(&["pistes", "widthM"]) / r.ground_scale) * px * 1.6).max(3.0) as f32;
    let side = PICKED_PX as f32;
    let elsewhere = PisteShape {
        points: vec![0.0, 0.0, side, 0.0, side, side, 0.0, side],
        holes: Vec::new(),
        area: true,
        fill: ROUTE_ELSEWHERE,
        edge: ROUTE_ELSEWHERE,
        edge_width: 1.0,
        fill_width: 0.0,
    };
    let shapes: Vec<PisteShape> = route
        .legs
        .iter()
        .filter(|leg| matches!(leg.what, LegWhat::Piste { .. }))
        .map(|leg| PisteShape {
            points: leg
                .line
                .iter()
                .flat_map(|p| [((p[0] / r.ground_scale + r.half) * px) as f32, ((p[2] / r.ground_scale + r.half) * px) as f32])
                .collect(),
            holes: Vec::new(),
            area: false,
            fill: 0xFFFF_FFFF,
            edge: 0xFFFF_FFFF,
            edge_width: width,
            fill_width: width,
        })
        .collect();
    (!shapes.is_empty()).then(|| PisteMap { size: PICKED_PX as u32, shapes: std::iter::once(elsewhere).chain(shapes).collect() })
}

impl Scene {
    /// The shown way's cables to draw marked, as `picked_cables`': its lifts' own, and its walks a
    /// little over the snow.
    pub(super) fn route_cables(&self, live: &Live, route: &ski::Route) -> Vec<f32> {
        let mut out = Vec::new();
        for leg in &route.legs {
            match leg.what {
                LegWhat::Lift { lift, .. } => {
                    for (piece, owner) in live.lifts.cable_lifts.iter().enumerate() {
                        if *owner == Some(lift) {
                            out.extend(self.cables.get(piece * 8..piece * 8 + 8).unwrap_or(&[]));
                        }
                    }
                }
                LegWhat::Walk => {
                    for w in leg.line.windows(2) {
                        for p in w {
                            out.extend([p[0] as f32, (p[1] + WALK_UP_M) as f32, p[2] as f32, 0.0]);
                        }
                    }
                }
                LegWhat::Piste { .. } => {}
            }
        }
        out
    }
}

#[uniffi::export]
impl Scene {
    /// A resort on its own: every lift a way can go to, in the scene's order (empty on a day).
    pub fn route_lifts(&self) -> Vec<RouteLift> {
        let Some(r) = &self.resort else { return Vec::new() };
        r.lifts
            .iter()
            .enumerate()
            .map(|(k, (facts, info))| RouteLift {
                index: k as u32,
                name: info.name.clone(),
                reference: info.reference.clone(),
                lift_type: facts.lift_type.clone(),
                open: r.lift_open[k],
                preparation: r.lift_preparation[k],
                length_m: info.length_m,
                rise_m: info.rise_m,
            })
            .collect()
    }

    /// A resort on its own: the ways from where the phone is, or from a lift's top, to lift `to_lift`'s
    /// bottom station: the quickest, then those with fewer lifts and the easiest when they're other ways
    /// (ski::route). Kept for `show_route`, which they replace; none shown till it's called.
    pub fn route(&self, from: RouteFrom, to_lift: u32, options: RouteOptions) -> RouteAnswer {
        let none = |problem| RouteAnswer { routes: Vec::new(), problem: Some(problem) };
        let Some(r) = &self.resort else { return none(RouteProblem::NoSuchLift) };
        let start = match from {
            RouteFrom::Lift { index } => RouteStart::LiftTop(index as usize),
            RouteFrom::Position { lat, lon, heading_deg } => {
                let Some([x, z]) = r.on_land(lat, lon) else { return none(RouteProblem::OffTheLand) };
                let at = [x, r.ground(x, z), z];
                match heading_deg.and_then(|h| r.toward(lat, lon, h)) {
                    Some(toward) => RouteStart::Moving(at, toward),
                    None => RouteStart::At(at),
                }
            }
        };
        let hardest = match options.hardest {
            RouteHardest::Blue => PisteColour::Blue,
            RouteHardest::Red => PisteColour::Red,
            RouteHardest::Black => PisteColour::Black,
        };
        let (network, _) = r.network();
        let found = network.routes(start, to_lift as usize, ski::RouteOptions { hardest, avoid_closed: options.avoid_closed });
        let mut live = self.live();
        live.routes.clear();
        if live.shown_route.take().is_some() && live.picked.is_none() {
            live.marked = live.marked.wrapping_add(1);
        }
        match found {
            Ok(routes) => {
                let answer = routes.iter().map(|route| route_of(r, network.ways(), route)).collect();
                live.routes = routes;
                RouteAnswer { routes: answer, problem: None }
            }
            Err(RouteError::NotOnSlopes) => none(RouteProblem::NotOnSlopes),
            Err(RouteError::NoWay) => none(RouteProblem::NoWay),
            Err(RouteError::NoSuchLift) => none(RouteProblem::NoSuchLift),
        }
    }

    /// A resort on its own: the way `index` of the last `route` marked on the land (its lifts' cables and
    /// its walks through `picked_cables`, its pistes through `picked_piste`; what was picked unpicked), or
    /// none. Frame's `marked` says when to fetch them.
    pub fn show_route(&self, index: Option<u32>) {
        let mut live = self.live();
        let shown = index.map(|k| k as usize).filter(|&k| k < live.routes.len());
        if live.shown_route != shown || live.picked.is_some() {
            live.shown_route = shown;
            live.picked = None;
            live.marked = live.marked.wrapping_add(1);
        }
    }

    /// A resort on its own: which leg of the shown way the phone at `lat`, `lon` is on, the nearest to it (between two
    /// that meet, the later: it's on its way); none with no way shown, or off it by more than OFF_WAY_M (the locate
    /// button's card then stays on its step).
    pub fn route_leg_at(&self, lat: f64, lon: f64) -> Option<u32> {
        let r = self.resort.as_ref()?;
        let at = r.on_land(lat, lon)?;
        let live = self.live();
        let route = live.shown_route.and_then(|k| live.routes.get(k))?;
        let lines: Vec<&[[f64; 3]]> = route.legs.iter().map(|l| l.line.as_slice()).collect();
        nearest_leg(&lines, at, OFF_WAY_M).map(|k| k as u32)
    }

    /// A resort on its own: the camera glides to see the shown way whole, or its leg `leg` (turned and
    /// tipped as it is; the whole way turned along the picture, and a long one seen from further above),
    /// in the picture above its bottom `covered` (density-independent pixels, as `frame`'s: what the
    /// phone's card hides). False, and nothing moves, with no way shown (or no such leg).
    pub fn orbit_frame_route(&self, leg: Option<u32>, covered: f64) -> bool {
        let Some(r) = &self.resort else { return false };
        let mut live = self.live();
        let Some(route) = live.shown_route.and_then(|k| live.routes.get(k)) else { return false };
        let points: Vec<[f64; 3]> = match leg {
            Some(k) => match route.legs.get(k as usize) {
                Some(leg) => leg.line.clone(),
                None => return false,
            },
            None => route.legs.iter().flat_map(|l| l.line.iter().copied()).collect(),
        };
        if points.is_empty() {
            return false;
        }
        see(&mut live, r, &points, covered, if leg.is_none() { Framing::Whole } else { Framing::Leg });
        true
    }
}

/// How `see` frames its points: a whole way (turned along the picture, a long one from further above, with
/// room round it), a leg of one as it is, or a lift or piste picked (as it is, with room round it).
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Framing {
    Whole,
    Leg,
    Picked,
}

/// The camera glides to see `points` (`x`, `y`, `z`) whole as `framing` says, in the picture above its bottom
/// `covered` (density-independent pixels: what the phone's card hides).
pub(super) fn see(live: &mut Live, r: &ResortFrame, points: &[[f64; 3]], covered: f64, framing: Framing) {
    let whole = framing == Framing::Whole;
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for p in points {
        lo = [lo[0].min(p[0]), lo[1].min(p[2])];
        hi = [hi[0].max(p[0]), hi[1].max(p[2])];
    }
    let at = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
    // The whole way also turned to lie along the picture's height, looking up the land; a leg as it is.
    let yaw = if whole { whole_way_yaw(points).map(|yaw| nearest_turn(live.cam.yaw, yaw)) } else { None };
    // A long way also from further above.
    let spread = (hi[0] - lo[0]).hypot(hi[1] - lo[1]);
    let pitch = whole.then(|| whole_way_pitch(spread, live.cam.pitch, r.pitch)).filter(|&p| p > live.cam.pitch);
    let (w, h) = if live.size.0 > 0.0 { live.size } else { (400.0, 800.0) };
    // Fitted in what the card leaves of the picture (at least a third of it), then the target moved so
    // the way is in the middle of that: as a finger moving the land up by half what's hidden.
    let covered = covered.clamp(0.0, h * 2.0 / 3.0);
    let seen = h - covered;
    let view = View {
        target: [at[0], r.ground(at[0], at[1]), at[1]],
        yaw: yaw.unwrap_or(live.cam.yaw),
        pitch: pitch.unwrap_or(live.cam.pitch),
        ..live.cam
    };
    let first = live.first_distance;
    // Fitted to the whole picture, then back by as much as the card takes of its height (the camera's
    // angle is the picture's height, so a shorter picture can't be fitted as one of its own), and a
    // little more round the whole way, or a lift or piste picked, so its ends are seen with what's round them.
    let room = if framing == Framing::Leg { 1.0 } else { WHOLE_ROOM };
    let fitted = fit_distance(&view, points, w, h) * h / seen.max(1.0) * room;
    let closest = if whole { 0.2 } else { 0.08 };
    let distance = if first > 0.0 { fitted.clamp(first * closest, first * 4.0) } else { fitted };
    // The land seen more from above moves further up the picture for each metre: less of it.
    let k = distance / h.max(1.0) * covered / 2.0 * r.pitch.sin() / view.pitch.sin().max(0.1);
    let (sin, cos) = view.yaw.sin_cos();
    let at = [at[0] + k * sin, at[1] + k * cos];
    live.touched = true;
    live.glide = None;
    live.fly = Some(Fly { at, distance: Some(distance), yaw, pitch });
}

/// Further than this off every leg of the way (metres on the flat), the phone isn't on it.
const OFF_WAY_M: f64 = 150.0;

/// The leg whose line (`x`, `y`, `z` points) passes nearest `at` (`x`, `z`), within `most` metres on the flat; of
/// two about as near (a metre), the later.
fn nearest_leg(lines: &[&[[f64; 3]]], at: [f64; 2], most: f64) -> Option<usize> {
    let off = |line: &[[f64; 3]]| -> f64 {
        let flat = |p: &[f64; 3]| [p[0], p[2]];
        match line {
            [] => f64::INFINITY,
            [one] => (one[0] - at[0]).hypot(one[2] - at[1]),
            _ => line
                .windows(2)
                .map(|w| {
                    let ([ax, az], [bx, bz]) = (flat(&w[0]), flat(&w[1]));
                    let (dx, dz) = (bx - ax, bz - az);
                    let t = (((at[0] - ax) * dx + (at[1] - az) * dz) / (dx * dx + dz * dz).max(1e-9)).clamp(0.0, 1.0);
                    (ax + t * dx - at[0]).hypot(az + t * dz - at[1])
                })
                .fold(f64::INFINITY, f64::min),
        }
    };
    let offs: Vec<f64> = lines.iter().map(|line| off(line)).collect();
    let nearest = offs.iter().copied().fold(f64::INFINITY, f64::min);
    if nearest > most {
        return None;
    }
    offs.iter().rposition(|&d| d <= nearest + 1.0)
}

#[cfg(test)]
mod tests {
    use super::{TOP_PITCH, nearest_leg, whole_way_pitch, whole_way_yaw};

    #[test]
    fn the_phone_is_on_the_leg_nearest_it_the_later_where_two_meet() {
        // A piste east 100 m, then a lift north 100 m from its end, then a piste back west.
        let piste = [[0.0, 0.0, 0.0], [100.0, 0.0, 0.0]];
        let lift = [[100.0, 0.0, 0.0], [100.0, 50.0, 100.0]];
        let back = [[100.0, 50.0, 100.0], [0.0, 50.0, 100.0]];
        let lines: [&[[f64; 3]]; 3] = [&piste, &lift, &back];
        assert_eq!(nearest_leg(&lines, [30.0, 5.0], 150.0), Some(0));
        assert_eq!(nearest_leg(&lines, [100.0, 0.0], 150.0), Some(1), "where they meet, the later");
        assert_eq!(nearest_leg(&lines, [96.0, 60.0], 150.0), Some(1));
        assert_eq!(nearest_leg(&lines, [40.0, 98.0], 150.0), Some(2));
        assert_eq!(nearest_leg(&lines, [500.0, 500.0], 150.0), None, "off the way");
    }
    use std::f64::consts::{FRAC_PI_2, PI};

    fn close(a: f64, b: f64) -> bool {
        (a - b + PI).rem_euclid(2.0 * PI) - PI < 1e-9 && (b - a + PI).rem_euclid(2.0 * PI) - PI < 1e-9
    }

    #[test]
    fn a_long_way_is_seen_from_further_above() {
        let resort = 0.56;
        assert_eq!(whole_way_pitch(400.0, resort, resort), resort, "a short way as the camera is");
        assert_eq!(whole_way_pitch(5000.0, resort, resort), TOP_PITCH, "a long one from above");
        let between = whole_way_pitch(1600.0, resort, resort);
        assert!(resort < between && between < TOP_PITCH, "{between}");
        assert_eq!(whole_way_pitch(5000.0, 1.3, resort), 1.3, "never lower than the camera already is");
    }

    #[test]
    fn a_way_lies_along_the_picture_looking_up_the_land() {
        // East up a slope (x rising, 10 m wide): the camera west of it, looking east, up.
        let up_east: Vec<[f64; 3]> = (0..=10).map(|i| [f64::from(i) * 100.0, f64::from(i) * 30.0, f64::from(i % 2) * 10.0]).collect();
        assert!(close(whole_way_yaw(&up_east).unwrap(), -FRAC_PI_2), "{:?}", whole_way_yaw(&up_east));
        // The same way the other way round: still looking up the land.
        let down_west: Vec<[f64; 3]> = up_east.iter().rev().copied().collect();
        assert!(close(whole_way_yaw(&down_west).unwrap(), -FRAC_PI_2));
        // Level, north to south (z falling): the camera at its start, north.
        let level: Vec<[f64; 3]> = (0..=10).map(|i| [f64::from(i % 2) * 5.0, 1000.0, 500.0 - f64::from(i) * 100.0]).collect();
        assert!(close(whole_way_yaw(&level).unwrap(), 0.0), "{:?}", whole_way_yaw(&level));
        // About as wide as long, or a point: the camera keeps its turn.
        let square = [[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [100.0, 0.0, 100.0], [0.0, 0.0, 100.0]];
        assert_eq!(whole_way_yaw(&square), None);
        assert_eq!(whole_way_yaw(&[[1.0, 2.0, 3.0]]), None);
    }
}
