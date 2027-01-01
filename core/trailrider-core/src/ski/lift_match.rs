//! Which lift each ride went up: matched to the lifts on the map, and drawn where they really are
//! (web/src/core/ski/lifts.ts). Lifts are their index in the merged data.

use super::data::SkiData;
use super::geo::{Frame, Polyline, bounds, median};
use super::resort::ResortFinding;
use super::types::{LiftFacts, LiftInfo, LiftKind, LiftRide, Point2, RecognisedLift, ResortLift, SkiLift, TwinLift};
use crate::Day;
use crate::math::js_round;
use crate::samples::{Samples, State, lift_stretches};
use std::collections::HashMap;

const NEAR_M: f64 = 200.0; // lifts whose line passes this close to a ride are candidates
const MATCH_M: f64 = 60.0; // a ride's points lie this close to its lift's line, as a median
const MIN_COVER: f64 = 0.5; // and go up at least this part of it...
const CLOSE_M: f64 = 20.0; // ...or, this close, at least CLOSE_ALONG_M of it: a ride cut short (got off at a
const CLOSE_ALONG_M: f64 = 150.0; // middle station, or a flatter stretch split it in two) is still on that lift
const EXTEND_M: f64 = 25.0; // samples next to a ride this close to its lift's line, still going up it, are on it too
const TWIN_M: f64 = 30.0; // lifts of a kind whose stations are both this close are one lift in the animation
const LOOP_M: f64 = 25.0; // a funicular's piece all this close to a longer one of its resort is its passing loop
const HALL_M: f64 = 50.0; // a tunnel shorter than this at a track's end is its station's hall, drawn in the open
const PIECE_M: f64 = 15.0; // a funicular's pieces on the map, one ending this close to where the next starts, are one track
/// Lifts no longer running, left off it too.
const GONE: [&str; 2] = ["disused", "abandoned"];
/// A speed from the map's ride time is believed between these, in m/s (a magic carpet to a funicular).
const SPEEDS: [f64; 2] = [0.2, 15.0];

/// OpenSkiData's lift types as the engine's kinds of lift; the others go up as chairlifts.
pub fn lift_kind(kind: Option<&str>) -> LiftKind {
    match kind {
        Some("gondola" | "mixed_lift") => LiftKind::Gondola,
        Some("cable_car") => LiftKind::Tram,
        Some("funicular" | "railway") => LiftKind::Funicular,
        Some("t-bar" | "drag_lift") => LiftKind::Tbar,
        Some("platter") => LiftKind::Platter,
        Some("j-bar") => LiftKind::Jbar,
        Some("rope_tow") => LiftKind::Ropetow,
        Some("magic_carpet") => LiftKind::Carpet,
        _ => LiftKind::Chair,
    }
}

/// The day's rides: unbroken stretches of lift samples, long enough to be one.
pub(super) fn rides_of(day: &Day) -> Vec<(usize, usize)> {
    lift_stretches(&day.meta.activities, &day.samples, f64::from(day.meta.sample_s), crate::lift_scene::MIN_LIFT_S)
}

fn line_of(frame: &Frame, lift: &SkiLift) -> Vec<Point2> {
    lift.c.iter().map(|c| frame.ground_at(c[0], c[1])).collect()
}

/// The whole line `c` of a lift where it bends (a track, or a cable at its angle stations; the tiles leave
/// out points a few metres off a straight line), in the samples' units: none for a straight one.
fn path_of(frame: &Frame, c: &[Vec<f64>]) -> Vec<Point2> {
    if c.len() < 3 {
        return Vec::new();
    }
    c.iter().map(|c| frame.local(c[0], c[1])).collect()
}

/// A funicular's line, whole: its points, whether each piece between two of them is in a tunnel, and the
/// lifts of the map joined to it.
struct Track {
    c: Vec<Vec<f64>>,
    under: Vec<bool>,
    pieces: Vec<usize>,
}

impl Track {
    /// Whether all of it is underground.
    fn buried(&self) -> bool {
        self.under.iter().all(|&u| u)
    }

    /// Where it is underground, from and to along it (0 to 1), when only some of it is: not a station's hall (HALL_M).
    fn stretches(&self, frame: &Frame) -> Vec<[f64; 2]> {
        if self.buried() {
            return Vec::new();
        }
        let mut at = 0.0;
        let mut found: Vec<[f64; 2]> = Vec::new();
        for (w, &under) in self.c.windows(2).zip(&self.under) {
            let (a, b) = (frame.ground_at(w[0][0], w[0][1]), frame.ground_at(w[1][0], w[1][1]));
            let to = at + (b[0] - a[0]).hypot(b[1] - a[1]);
            match found.last_mut().filter(|last| last[1] == at) {
                Some(last) if under => last[1] = to,
                _ if under => found.push([at, to]),
                _ => {}
            }
            at = to;
        }
        found.retain(|&[from, to]| to - from >= HALL_M || (from > 0.0 && to < at));
        found.into_iter().map(|[from, to]| [from / at, to / at]).collect()
    }
}

/// A funicular's whole line, where the map has it in pieces (of its type and resort, each starting
/// where the last ended, none `taken`): lift `k`'s with the pieces joined to it, and which they are.
fn whole_track(data: &SkiData, frame: &Frame, k: usize, of_resort: &dyn Fn(&SkiLift) -> bool, taken: &[usize]) -> Track {
    let lifts = &data.lifts;
    let mut c = lifts[k].c.clone();
    let buried = |k: usize| vec![lifts[k].tunnel.unwrap_or(false); lifts[k].c.len() - 1];
    let mut under = buried(k);
    let mut pieces = Vec::new();
    if lift_kind(lifts[k].kind.as_deref()) != LiftKind::Funicular {
        return Track { c, under, pieces };
    }
    let near = |a: &[f64], b: &[f64]| {
        let (p, q) = (frame.ground_at(a[0], a[1]), frame.ground_at(b[0], b[1]));
        (p[0] - q[0]).hypot(p[1] - q[1]) <= PIECE_M
    };
    loop {
        // Not back to where it has been: the other side of a passing loop, drawn the other way (a piece short
        // enough ends near where it starts anyway).
        let back = |j: usize, end: usize| length_of(&lifts[j].c, frame) > 2.0 * PIECE_M && c.iter().any(|q| near(&lifts[j].c[end], q));
        let next = (0..lifts.len()).find(|&j| {
            let l = &lifts[j];
            j != k
                && !pieces.contains(&j)
                && !taken.contains(&j)
                && l.c.len() >= 2
                && l.kind == lifts[k].kind
                && of_resort(l)
                && ((near(&l.c[0], &c[c.len() - 1]) && !back(j, l.c.len() - 1)) || (near(&l.c[l.c.len() - 1], &c[0]) && !back(j, 0)))
        });
        let Some(j) = next else { break };
        let piece = &lifts[j].c;
        if near(&piece[0], &c[c.len() - 1]) && !back(j, piece.len() - 1) {
            c.extend(piece.iter().skip(1).cloned());
            under.extend(buried(j));
        } else {
            c = piece.iter().cloned().chain(c.into_iter().skip(1)).collect();
            under = buried(j).into_iter().chain(under).collect();
        }
        pieces.push(j);
    }
    Track { c, under, pieces }
}

fn ground_sample(frame: &Frame, samples: &[f32], i: usize) -> Point2 {
    samples.xy(i).map(|v| v * frame.ground)
}

/// Which lift each ride went up: the one whose line its points follow most closely (a median within
/// MATCH_M), going up it, over at least MIN_COVER of it, or over CLOSE_ALONG_M within CLOSE_M. A ride
/// on no lift on the map is left out.
pub(super) fn match_rides(day: &Day, lifts: &[SkiLift]) -> Vec<LiftRide> {
    let frame = Frame::of(day);
    let lines: Vec<(Polyline, [f64; 4])> = lifts
        .iter()
        .map(|lift| {
            let points = line_of(&frame, lift);
            let b = bounds(points.iter().copied());
            (Polyline::new(points), b)
        })
        .collect();
    let mut out = Vec::new();
    for (from, to) in rides_of(day) {
        let points: Vec<Point2> = (from..=to).map(|i| ground_sample(&frame, &day.samples, i)).collect();
        let [x0, y0, x1, y1] = bounds(points.iter().copied());
        let mut best: Option<(usize, f64)> = None;
        for (k, (line, b)) in lines.iter().enumerate() {
            if b[0] > x1 + NEAR_M || b[2] < x0 - NEAR_M || b[1] > y1 + NEAR_M || b[3] < y0 - NEAR_M {
                continue;
            }
            let near: Vec<_> = points.iter().map(|&p| line.nearest(p)).collect();
            let distance = median(&near.iter().map(|n| n.d).collect::<Vec<_>>());
            let along = near[near.len() - 1].s - near[0].s;
            let cover = if line.length() > 0.0 { along / line.length() } else { 0.0 };
            let on_it = distance <= MATCH_M && cover >= MIN_COVER;
            let partly = distance <= CLOSE_M && along >= CLOSE_ALONG_M;
            if !on_it && !partly {
                continue;
            }
            let score = distance + MATCH_M * (1.0 - cover.min(1.0));
            if best.is_none_or(|(_, s)| score < s) {
                best = Some((k, score));
            }
        }
        if let Some((lift, _)) = best {
            out.push(LiftRide { from, to, lift });
        }
    }
    out
}

/// Each matched ride stretched over the samples either side that are still on its lift: within
/// EXTEND_M of its line, and going up it. Climbing speed alone misses a lift's flatter ends, so the
/// rider would ski up under the cable and board past the station, or get off before the top.
/// Standing still (the queue) ends it. Returns a copy of the samples, those marked as on a lift.
pub(super) fn extend_rides(day: &Day, lifts: &[SkiLift], rides: &[LiftRide]) -> (Vec<f32>, Vec<LiftRide>) {
    let frame = Frame::of(day);
    let mut samples = day.samples.clone();
    let mut lines: HashMap<usize, Polyline> = HashMap::new();
    let mut out = rides.to_vec();
    for k in 0..out.len() {
        let ride = out[k];
        let activity =
            day.meta.activities.iter().find(|a| ride.from >= a.offset && ride.from < a.offset + a.count).expect("a ride is in an activity");
        let first = activity.offset.max(if k > 0 { out[k - 1].to + 1 } else { 0 });
        let last = (activity.offset + activity.count - 1).min(if k + 1 < out.len() { out[k + 1].from - 1 } else { usize::MAX });
        let line = lines.entry(ride.lift).or_insert_with(|| Polyline::new(line_of(&frame, &lifts[ride.lift])));
        let on_it = |samples: &[f32], i: usize, beyond: f64, way: f64| {
            if samples.state(i) != State::Run {
                return None; // already a lift, or a gap
            }
            let n = line.nearest(ground_sample(&frame, samples, i));
            (n.d <= EXTEND_M && (n.s - beyond) * way > 0.5).then_some(n.s)
        };
        let (mut from, mut to) = (ride.from, ride.to);
        let mut s = line.nearest(ground_sample(&frame, &samples, from)).s;
        let mut i = from;
        while i > first {
            i -= 1;
            let Some(next) = on_it(&samples, i, s, -1.0) else { break };
            (from, s) = (i, next);
        }
        let mut s = line.nearest(ground_sample(&frame, &samples, to)).s;
        let mut i = to + 1;
        while i <= last {
            let Some(next) = on_it(&samples, i, s, 1.0) else { break };
            (to, s) = (i, next);
            i += 1;
        }
        for i in from..=to {
            samples.set_state(i, State::Lift);
        }
        out[k] = LiftRide { from, to, lift: ride.lift };
    }
    (samples, out)
}

/// The engine's view of the matched rides: each lift's kind and its line in the samples' units.
/// Twins, the two tracks of a double T-bar for one, are one lift: of a kind, both their stations
/// within TWIN_M of each other's, which is less than the animation's lift is wide. Their line runs
/// between theirs.
pub(super) fn recognised_lifts(day: &Day, lifts: &[SkiLift], rides: &[LiftRide]) -> Vec<RecognisedLift> {
    let frame = Frame::of(day);
    let ends = |k: usize| {
        let (b, t) = (lifts[k].bottom(), lifts[k].top());
        [frame.local(b[0], b[1]), frame.local(t[0], t[1])]
    };
    let apart = |a: Point2, b: Point2| (a[0] - b[0]).hypot(a[1] - b[1]) * frame.ground;
    let twins = |a: usize, b: usize| {
        let ([a0, a1], [b0, b1]) = (ends(a), ends(b));
        lift_kind(lifts[a].kind.as_deref()) == lift_kind(lifts[b].kind.as_deref()) && apart(a0, b0) <= TWIN_M && apart(a1, b1) <= TWIN_M
    };
    // Each lift ridden, with the twins ridden before it.
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for ride in rides {
        if groups.iter().any(|g| g.contains(&ride.lift)) {
            continue;
        }
        match groups.iter_mut().find(|g| g.iter().any(|&other| twins(ride.lift, other))) {
            Some(group) => group.push(ride.lift),
            None => groups.push(vec![ride.lift]),
        }
    }
    let mut ids: HashMap<usize, String> = HashMap::new();
    rides
        .iter()
        .map(|ride| {
            let g = groups.iter().position(|g| g.contains(&ride.lift)).expect("every ride's lift is in a group");
            let next = ids.len();
            let id = ids.entry(g).or_insert_with(|| lifts[groups[g][0]].osm.clone().unwrap_or_else(|| format!("lift-{next}"))).clone();
            let mean = |end: usize| {
                let points: Vec<Point2> = groups[g].iter().map(|&l| ends(l)[end]).collect();
                let count = points.len() as f64;
                [points.iter().map(|p| p[0]).sum::<f64>() / count, points.iter().map(|p| p[1]).sum::<f64>() / count]
            };
            let lift = &lifts[ride.lift];
            RecognisedLift {
                from: ride.from,
                to: ride.to,
                kind: lift_kind(lift.kind.as_deref()),
                id,
                line: [mean(0), mean(1)],
                path: path_of(&frame, &lift.c),
                facts: facts_of(lift, &frame),
            }
        })
        .collect()
}

/// The rest of the day's resort's lifts, each once: liftradar's resort's, or else those of the
/// OpenSkiData areas of its name. Not the ones ridden, nor their twins, nor any no longer running.
/// The scene cuts them at the land's edge, as the ridden ones.
pub(super) fn resort_lifts(day: &Day, data: &SkiData, rides: &[LiftRide], resort: &ResortFinding) -> Vec<ResortLift> {
    let of_resort: Box<dyn Fn(&SkiLift) -> bool> = match resort {
        ResortFinding::LookUp { lr, .. } | ResortFinding::Found(Some(super::Resort { lr: Some(lr), .. })) => {
            let lr = lr.clone();
            Box::new(move |lift| lift.lr.as_deref() == Some(lr.as_str()))
        }
        ResortFinding::Found(Some(super::Resort { name, .. })) => {
            let areas: Vec<usize> =
                (0..data.areas.len()).filter(|&a| data.areas[a].lr.is_none() && data.areas[a].name.as_deref() == Some(name)).collect();
            Box::new(move |lift| lift.areas.iter().any(|a| areas.contains(a)))
        }
        ResortFinding::Found(None) => return Vec::new(),
    };
    standing(data, &Frame::of(day), rides.iter().map(|r| r.lift).collect(), of_resort).0.into_iter().map(|(lift, _)| lift).collect()
}

/// A liftradar resort's lifts (`lr`, <country>/<id>), seen on its own with no day: every one still
/// running, each once, in the units of `origin` and `unit_m`
/// (as a day's meta has them) at latitude `lat`.
pub fn lifts_of_resort(data: &SkiData, lr: &str, origin: Point2, unit_m: f64, lat: f64) -> Vec<ResortLift> {
    lifts_and_info_of_resort(data, |of| of == Some(lr), &Frame::at(origin, unit_m, lat)).0.into_iter().map(|(lift, _)| lift).collect()
}

/// As lifts_of_resort, in `frame`'s units, with what the map says of each for a page to show; and the twins drawn
/// as one of them. The resort's are those whose `lr` it is `of`: a linked area's are several resorts'.
pub(super) fn lifts_and_info_of_resort(
    data: &SkiData,
    of: impl Fn(Option<&str>) -> bool,
    frame: &Frame,
) -> (Vec<(ResortLift, LiftInfo)>, Vec<TwinLift>) {
    standing(data, frame, Vec::new(), Box::new(|lift: &SkiLift| of(lift.lr.as_deref())))
}

/// The lifts `of_resort`, but not those `taken` nor their twins, each with what the map says of it; and the twins
/// of those drawn here, each with what the map says of it and the lift it's drawn as.
fn standing(
    data: &SkiData,
    frame: &Frame,
    mut taken: Vec<usize>,
    of_resort: Box<dyn Fn(&SkiLift) -> bool + '_>,
) -> (Vec<(ResortLift, LiftInfo)>, Vec<TwinLift>) {
    let lifts = &data.lifts;
    let ends = |k: usize| {
        let (b, t) = (lifts[k].bottom(), lifts[k].top());
        [frame.local(b[0], b[1]), frame.local(t[0], t[1])]
    };
    let apart = |a: Point2, b: Point2| (a[0] - b[0]).hypot(a[1] - b[1]) * frame.ground;
    let twins = |a: usize, b: usize| {
        let ([a0, a1], [b0, b1]) = (ends(a), ends(b));
        lift_kind(lifts[a].kind.as_deref()) == lift_kind(lifts[b].kind.as_deref()) && apart(a0, b0) <= TWIN_M && apart(a1, b1) <= TWIN_M
    };
    let info_of = |lift: &SkiLift, c: &[Vec<f64>]| {
        let rise = match (c[0].get(2), c[c.len() - 1].get(2)) {
            (Some(a), Some(b)) => Some(js_round(b - a)),
            _ => None,
        };
        LiftInfo {
            name: lift.name.clone(),
            reference: lift.reference.clone(),
            length_m: js_round(length_of(c, frame)),
            rise_m: rise,
            duration_s: lift.duration.filter(|&d| d > 0.0),
        }
    };
    let mut out: Vec<(ResortLift, LiftInfo)> = Vec::new();
    let mut twin_lifts: Vec<TwinLift> = Vec::new();
    // Which of `out` each lift taken here is drawn as: a twin's or a piece's item goes with it.
    let mut drawn_as: Vec<(usize, usize)> = Vec::new();
    let running = |lift: &SkiLift| !lift.status.as_deref().is_some_and(|status| GONE.contains(&status));
    let here: Vec<usize> = (0..lifts.len()).filter(|&k| running(&lifts[k]) && lifts[k].c.len() >= 2 && of_resort(&lifts[k])).collect();
    for k in here {
        let lift = &lifts[k];
        if let Some(&t) = taken.iter().find(|&&t| t == k || twins(k, t)) {
            if let Some(&(_, o)) = drawn_as.iter().find(|(d, _)| *d == t) {
                let drawn = &mut out[o].0;
                push_new(&mut drawn.items, lift.item.as_ref());
                push_new(&mut drawn.resorts, lift.lr.as_ref());
                if t != k {
                    twin_lifts.push(TwinLift {
                        drawn_as: o,
                        line: lift.c.iter().map(|p| frame.local(p[0], p[1])).collect(),
                        facts: facts_of(lift, frame),
                        info: info_of(lift, &lift.c),
                    });
                }
            }
            continue;
        }
        taken.push(k);
        let track = whole_track(data, frame, k, &*of_resort, &taken);
        let (c, pieces) = (&track.c, &track.pieces);
        let (mut items, mut resorts): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
        for p in std::iter::once(k).chain(pieces.iter().copied()) {
            push_new(&mut items, lifts[p].item.as_ref());
            push_new(&mut resorts, lifts[p].lr.as_ref());
        }
        drawn_as.extend(std::iter::once(k).chain(pieces.iter().copied()).map(|p| (p, out.len())));
        taken.extend(pieces.iter().copied());
        let id = lift.osm.clone().unwrap_or_else(|| format!("resort-lift-{k}"));
        let line = [frame.local(c[0][0], c[0][1]), frame.local(c[c.len() - 1][0], c[c.len() - 1][1])];
        let info = info_of(lift, c);
        let resort_lift = ResortLift {
            kind: lift_kind(lift.kind.as_deref()),
            id,
            line,
            path: path_of(frame, c),
            facts: LiftFacts { tunnel: track.buried(), ..facts_of(lift, frame) },
            under: track.stretches(frame),
            items,
            resorts,
            whole: c.iter().map(|p| frame.local(p[0], p[1])).collect(),
            open: None,
            preparation: false,
        };
        out.push((resort_lift, info));
    }
    join_loops(&mut out, &mut twin_lifts, frame);
    (out, twin_lifts)
}

/// A funicular's passing loop, the map's line of its own beside the track (LOOP_M), goes with the track: found
/// once the tracks are whole, as a short piece of one (a bridge) is as close to the next.
fn join_loops(lifts: &mut Vec<(ResortLift, LiftInfo)>, twins: &mut Vec<TwinLift>, frame: &Frame) {
    let ground = |lift: &ResortLift| lift.whole.iter().map(|p| p.map(|v| v * frame.ground)).collect::<Vec<Point2>>();
    let tracks: Vec<Option<Polyline>> =
        lifts.iter().map(|(lift, _)| (lift.kind == LiftKind::Funicular).then(|| Polyline::new(ground(lift)))).collect();
    let length = |k: usize| tracks[k].as_ref().map_or(0.0, Polyline::length);
    let track_of = |k: usize| {
        let own = tracks[k].as_ref()?.length();
        // All along it, not only where it bends.
        let line = ground(&lifts[k].0);
        let points: Vec<Point2> = line
            .windows(2)
            .flat_map(|w| {
                let steps = ((w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]) / LOOP_M).ceil().max(1.0) as usize;
                (0..=steps).map(move |i| [0, 1].map(|x| w[0][x] + (w[1][x] - w[0][x]) * i as f64 / steps as f64))
            })
            .collect();
        let along = (0..lifts.len()).filter(|&j| {
            lifts[j].0.facts.lift_type == lifts[k].0.facts.lift_type
                && tracks[j].as_ref().is_some_and(|t| t.length() > 2.0 * own && points.iter().all(|&p| t.nearest(p).d <= LOOP_M))
        });
        along.max_by(|&a, &b| length(a).total_cmp(&length(b)))
    };
    let tracks_of: Vec<Option<usize>> = (0..lifts.len()).map(track_of).collect();
    // A loop beside a loop goes with that one's track: each is over twice as long, so this ends.
    let last = |mut j: usize| {
        while let Some(next) = tracks_of[j] {
            j = next;
        }
        j
    };
    let loops: Vec<(usize, usize)> = (0..lifts.len()).filter_map(|k| tracks_of[k].map(|j| (k, last(j)))).collect();
    for &(k, j) in &loops {
        let (items, resorts) = (lifts[k].0.items.clone(), lifts[k].0.resorts.clone());
        items.iter().for_each(|item| push_new(&mut lifts[j].0.items, Some(item)));
        resorts.iter().for_each(|resort| push_new(&mut lifts[j].0.resorts, Some(resort)));
    }
    // Asked for by its own line, a loop is the track it's drawn as.
    for &(k, j) in &loops {
        twins.iter_mut().filter(|twin| twin.drawn_as == k).for_each(|twin| twin.drawn_as = j);
        let (line, facts, info) = (lifts[k].0.whole.clone(), lifts[j].0.facts.clone(), lifts[j].1.clone());
        twins.push(TwinLift { drawn_as: j, line, facts, info });
    }
    // From the last, so those before keep their places.
    for &(k, _) in loops.iter().rev() {
        lifts.remove(k);
        twins.iter_mut().filter(|twin| twin.drawn_as > k).for_each(|twin| twin.drawn_as -= 1);
    }
}

/// `value` at the end of `list`, unless it's none or already there.
fn push_new(list: &mut Vec<String>, value: Option<&String>) {
    if let Some(value) = value.filter(|v| !list.contains(v)) {
        list.push(value.clone());
    }
}

/// The most a cabin holds: more is a slip on the map (Flaine's Grandes Platières has 2080, its people an hour).
const MAX_SEATS: u32 = 250;

/// What the map says of a lift: its type, seats, bubble, heating, tunnel, and its speed from the ride time,
/// over its whole line and climb (a speed out of SPEEDS is left out, as a mistake on the map).
fn facts_of(lift: &SkiLift, frame: &Frame) -> LiftFacts {
    let length = length_of(&lift.c, frame);
    let speed = lift.duration.filter(|&d| d > 0.0).map(|d| length / d).filter(|v| (SPEEDS[0]..=SPEEDS[1]).contains(v));
    LiftFacts {
        lift_type: lift.kind.clone(),
        seats: lift.occupancy.filter(|n| (1..=MAX_SEATS).contains(n)),
        bubble: lift.bubble.unwrap_or(false),
        heating: lift.heating.unwrap_or(false),
        tunnel: lift.tunnel.unwrap_or(false),
        speed,
        capacity: lift.capacity.filter(|&c| c > 0.0),
    }
}

/// A lift's line's length in ground metres, with the climb where it has heights.
fn length_of(c: &[Vec<f64>], frame: &Frame) -> f64 {
    c.windows(2)
        .map(|w| {
            let ([ax, ay], [bx, by]) = (frame.ground_at(w[0][0], w[0][1]), frame.ground_at(w[1][0], w[1][1]));
            let climb = match (w[0].get(2), w[1].get(2)) {
                (Some(a), Some(b)) => b - a,
                _ => 0.0,
            };
            (bx - ax).hypot(by - ay).hypot(climb)
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lifts(json: &str, lr: &str, at: Point2) -> Vec<ResortLift> {
        let data = SkiData::merge("", &[Some(json)]).unwrap();
        lifts_of_resort(&data, lr, crate::earth::to_mercator(at[0], at[1]), 40_075_016.68, at[1])
    }

    #[test]
    fn a_lift_has_no_more_seats_than_a_cabin_holds() {
        let seats = |n: u32| {
            let json = format!(
                r#"{{"v":1,"areas":[],"lifts":[{{"type":"gondola","lr":"at/s","areas":[],"occupancy":{n},
                "c":[[12.56979,47.64887,1072],[12.57916,47.64274,1254]]}}]}}"#
            );
            lifts(&json, "at/s", [12.57, 47.645])[0].facts.seats
        };
        assert_eq!([seats(0), seats(24), seats(250), seats(2080)], [None, Some(24), Some(250), None]);
    }

    #[test]
    fn a_drag_lift_bends_where_the_map_has_it_bend() {
        // Steinplatte's Kurvenlift.
        let json = r#"{"v":1,"areas":[],"lifts":[{"type":"t-bar","name":"Kurvenlift","lr":"at/s","areas":[],
            "c":[[12.56979,47.64887,1072],[12.57626,47.64594,1194],[12.57916,47.64274,1254]]}]}"#;
        let found = lifts(json, "at/s", [12.5745, 47.6458]);
        assert_eq!(found[0].path.len(), 3);
        assert_eq!([found[0].path[0], found[0].path[2]], found[0].line);
    }

    /// Axamer Lizum's Olympiabahn: its lower station's hall (the map's tunnel), its passing loop and its track.
    fn olympiabahn_json(tunnel: [bool; 2]) -> String {
        format!(
            r#"{{"v":1,"areas":[],"lifts":[
            {{"type":"funicular","osm":"way/1","lr":"at/a","areas":[],"tunnel":{},"c":[[11.30286,47.19386],[11.30249,47.1937]]}},
            {{"type":"funicular","osm":"way/2","lr":"at/a","areas":[],"c":[[11.29225,47.18812],[11.29346,47.18846]]}},
            {{"type":"funicular","osm":"way/3","lr":"at/a","item":"at/a/L","areas":[],"tunnel":{},"c":[[11.30249,47.1937],
              [11.30019,47.19266],[11.2995,47.1922],[11.29659,47.18986],[11.29535,47.1891],[11.29346,47.18846],
              [11.28927,47.1873],[11.28874,47.18708],[11.28223,47.18318]]}}]}}"#,
            tunnel[0], tunnel[1]
        )
    }

    fn olympiabahn(tunnel: [bool; 2]) -> Vec<ResortLift> {
        lifts(&olympiabahn_json(tunnel), "at/a", [11.2925, 47.1885])
    }

    #[test]
    fn a_funicular_is_one_track_in_the_open_but_where_its_tunnel_is() {
        let open = olympiabahn([true, false]);
        assert_eq!(open.len(), 1, "its passing loop is not a lift of its own");
        assert!(
            !open[0].facts.tunnel && open[0].under.is_empty(),
            "a station's hall is no tunnel: {:?} {:?}",
            open[0].facts,
            open[0].under
        );
        assert_eq!((open[0].path.len(), &open[0].items[..]), (10, &["at/a/L".to_owned()][..]));
        // Asked for by its loop's line, it's found.
        let data = SkiData::merge("", &[Some(&olympiabahn_json([true, false]))]).unwrap();
        let frame = Frame::at(crate::earth::to_mercator(11.2925, 47.1885), 40_075_016.68, 47.1885);
        let (_, twins) = lifts_and_info_of_resort(&data, |lr| lr == Some("at/a"), &frame);
        assert_eq!((twins.len(), twins[0].drawn_as, twins[0].line.len()), (1, 0, 2));
        // The other way round, all but the first of it is underground; and all of it.
        let most = olympiabahn([false, true]);
        assert!(!most[0].facts.tunnel);
        assert!((most[0].under[0][0] - 0.0166).abs() < 0.002 && (most[0].under[0][1] - 1.0).abs() < 1e-9, "{:?}", most[0].under);
        let all = olympiabahn([true, true]);
        assert!(all[0].facts.tunnel && all[0].under.is_empty());
    }

    #[test]
    fn a_short_piece_of_a_track_is_not_its_passing_loop() {
        // A track in three, the middle one a 9 m tunnel, as close to the others as a loop would be.
        let json = r#"{"v":1,"areas":[],"lifts":[
            {"type":"funicular","osm":"way/1","lr":"at/a","areas":[],"c":[[11.3,47.19],[11.3,47.195]]},
            {"type":"funicular","osm":"way/2","lr":"at/a","areas":[],"tunnel":true,"c":[[11.3,47.195],[11.3,47.19508]]},
            {"type":"funicular","osm":"way/3","lr":"at/a","areas":[],"c":[[11.3,47.19508],[11.3,47.2]]}]}"#;
        let found = lifts(json, "at/a", [11.3, 47.195]);
        assert_eq!((found.len(), found[0].path.len(), found[0].under.len()), (1, 4, 1));
    }

    #[test]
    fn a_passing_loops_other_side_drawn_downwards_does_not_turn_the_track_back() {
        // As Cairngorm's: up one side of the loop, down the other, and on up.
        let json = r#"{"v":1,"areas":[],"lifts":[
            {"type":"funicular","osm":"way/1","lr":"at/a","areas":[],"c":[[11.3,47.19],[11.3,47.195]]},
            {"type":"funicular","osm":"way/2","lr":"at/a","areas":[],"c":[[11.3,47.196],[11.3001,47.1955],[11.3,47.195]]},
            {"type":"funicular","osm":"way/3","lr":"at/a","areas":[],"c":[[11.3,47.195],[11.3,47.196]]},
            {"type":"funicular","osm":"way/4","lr":"at/a","areas":[],"c":[[11.3,47.196],[11.3,47.2]]}]}"#;
        let found = lifts(json, "at/a", [11.3, 47.195]);
        assert_eq!((found.len(), found[0].path.len()), (1, 4));
    }

    #[test]
    fn a_loop_beside_a_loop_goes_with_the_track() {
        // 2 km of track, a loop 20 m beside it, and a shorter one 20 m beside that, in every order.
        let line = |id: u32, lon: f64, from: f64, to: f64| {
            format!(
                r#"{{"type":"funicular","osm":"way/{id}","item":"at/a/{id}","lr":"at/a","areas":[],"c":[[{lon},{from}],[{lon},{to}]]}}"#
            )
        };
        let ways = [line(1, 11.3, 47.18, 47.198), line(2, 11.30026, 47.187, 47.1906), line(3, 11.30052, 47.188, 47.1889)];
        let frame = Frame::at(crate::earth::to_mercator(11.3, 47.189), 40_075_016.68, 47.189);
        for order in [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]] {
            let json = format!(r#"{{"v":1,"areas":[],"lifts":[{}]}}"#, order.map(|k| ways[k].clone()).join(","));
            let data = SkiData::merge("", &[Some(&json)]).unwrap();
            let (lifts, twins) = lifts_and_info_of_resort(&data, |lr| lr == Some("at/a"), &frame);
            assert_eq!((lifts.len(), lifts[0].0.id.as_str(), lifts[0].0.items.len()), (1, "way/1", 3), "{order:?}");
            assert_eq!(twins.iter().map(|t| t.drawn_as).collect::<Vec<_>>(), [0, 0], "{order:?}");
        }
    }
}
