//! The pistes as shapes for a picture over the land, which the engines paint in this order (the phones' `PisteMap`,
//! the web's pistes.ts): a day's plain, a resort's as liftradar's 2D maps draw them ("Pistes as shapes" in its
//! DEVELOPMENT.md): filled when open, striped when closed, pale where the status isn't known though the resort's
//! others are, bending through their lines' points instead of turning at them, chevrons the way they go.

use crate::look::{argb, look};
use crate::ski::{Piste, PisteColour};
use serde::Serialize;

type Point = [f64; 2];

/// One shape, in the picture's pixels (north up). An area is filled, then edged; a line is drawn edge first, wide, then
/// fill, narrower; both with round joins and caps. Colours are 0xAARRGGBB.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shape {
    /// x, y after each other.
    pub points: Vec<f32>,
    /// The holes in an area, as `points` each: not filled, but edged as the area is (an even-odd fill of them all).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub holes: Vec<Vec<f32>>,
    pub area: bool,
    pub fill: u32,
    pub edge: u32,
    pub edge_width: f32,
    pub fill_width: f32,
}

/// The square the picture is of: half-width `half` (local units, `ground_scale` metres each) round `centre`, `size`
/// pixels a side.
#[derive(Clone, Copy, Debug)]
pub struct Picture {
    pub centre: Point,
    pub half: f64,
    pub ground_scale: f64,
    pub size: f64,
}

/// Which goes over which: the harder shows where they overlap, a snow park over the pistes it's in.
const ORDER: [PisteColour; 6] =
    [PisteColour::Green, PisteColour::Blue, PisteColour::Red, PisteColour::Orange, PisteColour::Black, PisteColour::Park];

/// Between a closed piste's stripes, and a chevron: snow, as the land's shaders take it, but not quite the white the
/// web tells bare snow by, where the alpine map's trees may stand.
const SNOW: u32 = 0xFFF4_F4F4;
/// A colour is this far from white at most where the status isn't known: the realistic land's shaders bring every
/// colour back to one depth, but wash the snow with less of one this near white.
const PALE: f64 = 0.1;
const PALE_PARK: f64 = 0.125; // a snow park, whose turquoise is lost on the snow at that

// In metres, for pistes drawn as wide as they are.
const STRIPE_M: f64 = 11.0; // a stripe's width
const STRIPE_EVERY_M: f64 = 26.0; // from one to the next, across them
const CLOSED_EDGE_M: f64 = 5.0;
const CHEVRON_EVERY_M: f64 = 120.0;
const CHEVRON_M: [f64; 3] = [11.0, 10.0, 6.0]; // to each side, back, and how thick
const SHORTEST_M: f64 = 40.0; // what's left of a closed line outside its closed area, when shorter, isn't drawn
const LOOK_M: f64 = 20.0; // a chevron's way, between the points this far before and after
const CURVE_STEP_M: f64 = 10.0; // the pieces a bend is drawn in, no shorter
const CURVE_TURN: f64 = 0.15; // nor turning less, in radians

fn darker([r, g, b]: [f64; 3], by: f64) -> [f64; 3] {
    [r * by, g * by, b * by]
}

/// A colour no further than `limit` from white.
fn pale(colour: [f64; 3], limit: f64) -> [f64; 3] {
    let away = colour.iter().fold(0.0, |most: f64, c| most.max(1.0 - c));
    let by = if away > limit { limit / away } else { 1.0 };
    colour.map(|c| 1.0 - (1.0 - c) * by)
}

fn place(colour: PisteColour) -> Option<usize> {
    ORDER.iter().position(|&c| c == colour)
}

/// How a piste's edges and fill are: its colour, or on a stretch it shares with a harder one that one's at its edges.
fn colours(piste: &Piste) -> ([f64; 3], [f64; 3]) {
    let look = &look().pistes;
    let fill = look.colour(piste.colour);
    let edge = match piste.also {
        Some(also) => darker(look.colour(also), look.shared_edge),
        None => darker(fill, look.edge),
    };
    (fill, edge)
}

/// The pistes of a day, plain: easier ones first, so the harder one shows where they overlap.
pub fn day_shapes(pistes: &[Piste], picture: &Picture) -> Vec<Shape> {
    let brush = Brush::new(picture, 1.0);
    let mut sorted: Vec<&Piste> = pistes.iter().collect();
    sorted.sort_by_key(|p| place(p.colour));
    let mut out = Vec::new();
    for piste in sorted {
        let (fill, edge) = colours(piste);
        brush.plain(piste, fill, edge, &|line| brush.pixels(line), &mut out);
    }
    out
}

/// The pistes of a resort on its own, in their status (Piste::open): those not known to be open or closed first, then
/// the closed, then the open, as most lines in an area have no status of their own; over them all, the chevrons. `wide`:
/// the lines this many times as wide as they are, and what's drawn on them, for land so big they would be lost on it.
pub fn resort_shapes(pistes: &[Piste], picture: &Picture, wide: f64) -> Vec<Shape> {
    let brush = Brush::new(picture, wide);
    let known = pistes.iter().any(|p| p.open.is_some());
    let mut sorted: Vec<&Piste> = pistes.iter().collect();
    let rank = |p: &Piste| match p.open {
        None => 0,
        Some(false) => 1,
        Some(true) => 2,
    };
    sorted.sort_by_key(|p| (rank(p), place(p.colour)));
    let closed: Vec<Ring> =
        pistes.iter().filter(|p| p.open == Some(false)).filter_map(|p| p.areas.as_ref().map(|rings| Ring::new(rings, p.colour))).collect();
    let mut out = Vec::new();
    for piste in &sorted {
        let (fill, edge) = colours(piste);
        match piste.open {
            Some(false) => brush.striped(piste, fill, edge, &closed, &mut out),
            None if known => {
                let most = if piste.colour == PisteColour::Park { PALE_PARK } else { PALE };
                let [fill, edge] = [fill, edge].map(|c| pale(c, most));
                brush.plain(piste, fill, edge, &|line| brush.pixels(&brush.curve(line)), &mut out)
            }
            _ => brush.plain(piste, fill, edge, &|line| brush.pixels(&brush.curve(line)), &mut out),
        }
    }
    brush.chevrons(&sorted, &closed, &mut out);
    out
}

/// A closed area, its outer ring then its holes, with its box, to look points up in.
struct Ring<'a> {
    rings: &'a [Vec<Point>],
    colour: PisteColour,
    min: Point,
    max: Point,
}

impl<'a> Ring<'a> {
    fn new(rings: &'a [Vec<Point>], colour: PisteColour) -> Self {
        let fold = |f: fn(f64, f64) -> f64, from: f64| rings.iter().flatten().fold([from; 2], |m, p| [f(m[0], p[0]), f(m[1], p[1])]);
        Ring { rings, colour, min: fold(f64::min, f64::INFINITY), max: fold(f64::max, f64::NEG_INFINITY) }
    }

    fn holds(&self, [x, y]: Point) -> bool {
        if x < self.min[0] || x > self.max[0] || y < self.min[1] || y > self.max[1] {
            return false;
        }
        let mut odd = false;
        for (a, b) in self.rings.iter().flat_map(|ring| edges(ring)) {
            if (a[1] > y) != (b[1] > y) && x < a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
                odd = !odd;
            }
        }
        odd
    }
}

/// A ring's edges, the one that closes it too.
fn edges(ring: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    (0..ring.len()).map(|i| (ring[i], ring[(i + 1) % ring.len()]))
}

fn apart(a: Point, b: Point) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

fn length_of(line: &[Point]) -> f64 {
    line.windows(2).map(|w| apart(w[0], w[1])).sum()
}

/// The point `s` along a line (clamped to it).
fn point_at(line: &[Point], s: f64) -> Point {
    let mut left = s.max(0.0);
    for w in line.windows(2) {
        let d = apart(w[0], w[1]);
        if left <= d && d > 0.0 {
            let t = left / d;
            return [w[0][0] + (w[1][0] - w[0][0]) * t, w[0][1] + (w[1][1] - w[0][1]) * t];
        }
        left -= d;
    }
    line[line.len() - 1]
}

/// The way a line goes at `s`, `reach` before to `reach` after, of length 1; none where it turns back on itself.
fn way_at(line: &[Point], s: f64, reach: f64) -> Option<Point> {
    let (a, b) = (point_at(line, s - reach), point_at(line, s + reach));
    let d = apart(a, b);
    (d > 0.0).then(|| [(b[0] - a[0]) / d, (b[1] - a[1]) / d])
}

struct Brush {
    centre: Point,
    half: f64,
    /// Pixels a local unit.
    px: f64,
    /// Local units a metre of what's drawn on the pistes, as much wider as they are.
    metre: f64,
    /// A piste's width in pixels.
    width: f64,
    /// Local units a metre on the ground.
    ground: f64,
    wide: f64,
}

impl Brush {
    fn new(p: &Picture, wide: f64) -> Self {
        let px = p.size / (2.0 * p.half);
        Brush {
            centre: p.centre,
            half: p.half,
            px,
            metre: wide / p.ground_scale,
            width: (look().pistes.width_m / p.ground_scale) * px * wide,
            ground: 1.0 / p.ground_scale,
            wide,
        }
    }

    fn pixels(&self, points: &[Point]) -> Vec<f32> {
        let [cx, cy] = self.centre;
        points.iter().flat_map(|[x, y]| [((x - cx + self.half) * self.px) as f32, ((y - cy + self.half) * self.px) as f32]).collect()
    }

    /// An area, its outer ring then its holes.
    fn area(&self, rings: &[Vec<Point>], fill: u32, edge: u32, edge_width: f32) -> Option<Shape> {
        let (outer, holes) = rings.split_first()?;
        let holes = holes.iter().map(|ring| self.pixels(ring)).collect();
        Some(Shape { points: self.pixels(outer), holes, area: true, fill, edge, edge_width, fill_width: 0.0 })
    }

    /// A line of one colour, `width` metres wide.
    fn stroke(&self, points: &[Point], colour: u32, width: f64) -> Shape {
        let width = (width * self.metre * self.px).max(1.0) as f32;
        Shape {
            points: self.pixels(points),
            holes: Vec::new(),
            area: false,
            fill: colour,
            edge: colour,
            edge_width: width,
            fill_width: width,
        }
    }

    /// A piste filled in its colour, its line's points as `points` has them.
    fn plain(&self, piste: &Piste, fill: [f64; 3], edge: [f64; 3], points: &dyn Fn(&[Point]) -> Vec<f32>, out: &mut Vec<Shape>) {
        let (fill, edge, shared) = (argb(fill), argb(edge), piste.also.is_some());
        if let Some(areas) = &piste.areas {
            out.extend(self.area(areas, fill, edge, (self.width * if shared { 0.25 } else { 0.08 }).max(1.0) as f32));
            if self.wide > 1.0 {
                for ring in areas {
                    // As much wider as the lines are, in its own colour: a narrow one would be lost beside them.
                    let width = (self.width * (1.0 - 1.0 / self.wide)) as f32;
                    out.push(Shape {
                        points: self.pixels(&around(ring)),
                        holes: Vec::new(),
                        area: false,
                        fill,
                        edge: fill,
                        edge_width: width,
                        fill_width: width,
                    });
                }
            }
        } else if let Some(line) = &piste.line {
            out.push(Shape {
                points: points(line),
                holes: Vec::new(),
                area: false,
                fill,
                edge,
                edge_width: (self.width * if shared { 1.3 } else { 1.0 }).max(2.0) as f32,
                fill_width: (self.width * 0.84 * if shared { 0.85 } else { 1.0 }).max(1.0) as f32,
            });
        }
    }

    /// A closed piste: its edges, and stripes across it with the snow between them. A line only where it's outside
    /// the closed areas of its colour, whose stripes go on over it.
    fn striped(&self, piste: &Piste, fill: [f64; 3], edge: [f64; 3], closed: &[Ring], out: &mut Vec<Shape>) {
        let (fill, edge) = (argb(fill), argb(edge));
        let m = self.metre;
        if let Some(areas) = &piste.areas {
            out.extend(self.area(areas, SNOW, edge, (CLOSED_EDGE_M * m * self.px).max(1.0) as f32));
            out.extend(hatched(areas, STRIPE_EVERY_M * m, STRIPE_M * m).iter().map(|s| self.stroke(s, fill, STRIPE_M)));
        } else if let Some(line) = piste.line.as_ref().filter(|l| l.len() >= 2) {
            let over: Vec<&Ring> = closed.iter().filter(|r| r.colour == piste.colour).collect();
            for part in outside(&self.curve(line), &over, CURVE_STEP_M * self.ground) {
                let length = length_of(&part);
                if !over.is_empty() && length < SHORTEST_M * m && length < 0.99 * length_of(line) {
                    continue;
                }
                let edge_width = self.width.max(2.0);
                let fill_width = (edge_width - 2.0 * CLOSED_EDGE_M * m * self.px).max(1.0) as f32;
                out.push(Shape {
                    points: self.pixels(&part),
                    holes: Vec::new(),
                    area: false,
                    fill: SNOW,
                    edge,
                    edge_width: edge_width as f32,
                    fill_width,
                });
                // Across the line rather than the land, or one along the stripes would be all stripe or all snow.
                let reach = (look().pistes.width_m - STRIPE_M) / 2.0 * m;
                let count = (length / (STRIPE_EVERY_M * std::f64::consts::SQRT_2 * m)).round().max(1.0);
                for k in 0..count as usize {
                    let s = (k as f64 + 0.5) * length / count;
                    let Some([dx, dy]) = way_at(&part, s, LOOK_M / 2.0 * m) else { continue };
                    let [x, y] = point_at(&part, s);
                    let end = |side: f64| [x + (dx - dy) * reach * side, y + (dy + dx) * reach * side];
                    out.push(self.stroke(&[end(-1.0), end(1.0)], fill, STRIPE_M));
                }
            }
        }
    }

    /// Chevrons along the pistes' lines the way the map draws them, down, but not on what's closed: its stripes say
    /// enough. Not one on another where two lines are side by side or one goes on from the other.
    fn chevrons(&self, pistes: &[&Piste], closed: &[Ring], out: &mut Vec<Shape>) {
        let m = self.metre;
        let [aside, back, thick] = CHEVRON_M.map(|v| v * m);
        let every = CHEVRON_EVERY_M * m;
        let mut placed: Vec<Point> = Vec::new();
        // The open ones' first: a line there keeps its chevron from one with no status beside it.
        for piste in pistes.iter().rev().filter(|p| p.open != Some(false)) {
            let Some(line) = &piste.line else { continue };
            let line = self.curve(line);
            let length = length_of(&line);
            let count = (length / every).round();
            for k in 0..count as usize {
                let s = (k as f64 + 0.5) * length / count;
                let Some([dx, dy]) = way_at(&line, s, LOOK_M * m) else { continue };
                let [x, y] = point_at(&line, s);
                if placed.iter().any(|&p| apart(p, [x, y]) < every * 0.6)
                    || (piste.open.is_none() && closed.iter().any(|r| r.holds([x, y])))
                {
                    continue;
                }
                placed.push([x, y]);
                let tip = [x + dx * back / 2.0, y + dy * back / 2.0];
                let arm = |side: f64| [tip[0] - dx * back - dy * aside * side, tip[1] - dy * back + dx * aside * side];
                out.push(self.stroke(&[arm(1.0), tip, arm(-1.0)], SNOW, thick / m));
            }
        }
    }

    /// The tiles' lines are cut down to corners: a curve through the same points (centripetal Catmull-Rom, which
    /// doesn't swing out beside a short piece next to a long one), as liftradar's ski-shapes.js has it.
    fn curve(&self, line: &[Point]) -> Vec<Point> {
        let metre = self.ground;
        let mut p: Vec<Point> = Vec::with_capacity(line.len());
        for &q in line {
            if p.last().is_none_or(|&last| apart(last, q) > metre) {
                p.push(q);
            }
        }
        if p.len() < 3 {
            return line.to_vec();
        }
        let n = p.len();
        let beyond = |a: Point, b: Point| [2.0 * a[0] - b[0], 2.0 * a[1] - b[1]];
        let (before, after) = (beyond(p[0], p[1]), beyond(p[n - 1], p[n - 2]));
        let mut out = vec![p[0]];
        for i in 1..n {
            let c = [if i > 1 { p[i - 2] } else { before }, p[i - 1], p[i], if i + 1 < n { p[i + 1] } else { after }];
            let mut t = [0.0; 4];
            for j in 1..4 {
                t[j] = t[j - 1] + (apart(c[j - 1], c[j]) / metre).max(1.0).sqrt();
            }
            let turn = bend(c[0], c[1], c[2]) + bend(c[1], c[2], c[3]);
            let steps = (apart(c[1], c[2]) / metre / CURVE_STEP_M).ceil().min((turn / CURVE_TURN).ceil()).min(12.0) as usize;
            for s in 1..steps {
                let u = t[1] + (t[2] - t[1]) * s as f64 / steps as f64;
                let mix = |a: Point, b: Point, ta: f64, tb: f64| {
                    let w = (u - ta) / (tb - ta);
                    [a[0] + (b[0] - a[0]) * w, a[1] + (b[1] - a[1]) * w]
                };
                let a = [0, 1, 2].map(|j| mix(c[j], c[j + 1], t[j], t[j + 1]));
                let b = [0, 1].map(|j| mix(a[j], a[j + 1], t[j], t[j + 2]));
                out.push(mix(b[0], b[1], t[1], t[2]));
            }
            out.push(p[i]);
        }
        out
    }
}

/// How much a line turns at b, in radians.
fn bend(a: Point, b: Point, c: Point) -> f64 {
    let ([ux, uy], [vx, vy]) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
    (ux * vy - uy * vx).atan2(ux * vx + uy * vy).abs()
}

/// A ring as a line that ends where it starts.
fn around(ring: &[Point]) -> Vec<Point> {
    let mut out = ring.to_vec();
    if out.first() != out.last() {
        out.extend(ring.first());
    }
    out
}

/// The stripes over an area, slanting up to the right, `every` apart and `width` wide (their round ends inside it): all
/// areas' on the same lines, so two side by side are striped as one.
fn hatched(rings: &[Vec<Point>], every: f64, width: f64) -> Vec<[Point; 2]> {
    // Along the stripes and across them (y goes down).
    const D: f64 = std::f64::consts::FRAC_1_SQRT_2;
    let turned: Vec<Vec<Point>> = rings.iter().map(|ring| ring.iter().map(|&[x, y]| [(x - y) * D, (x + y) * D]).collect()).collect();
    let (low, high) = turned.iter().flatten().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), p| (l.min(p[1]), h.max(p[1])));
    let mut out = Vec::new();
    if !low.is_finite() || !high.is_finite() {
        return out;
    }
    for k in (low / every).ceil() as i64..=(high / every).floor() as i64 {
        let v = k as f64 * every;
        let mut cuts: Vec<f64> = turned
            .iter()
            .flat_map(|ring| edges(ring))
            .filter(|(a, b)| (a[1] > v) != (b[1] > v))
            .map(|(a, b)| a[0] + (v - a[1]) / (b[1] - a[1]) * (b[0] - a[0]))
            .collect();
        cuts.sort_by(f64::total_cmp);
        for pair in cuts.as_chunks::<2>().0 {
            let (from, to) = (pair[0] + width / 2.0, pair[1] - width / 2.0);
            if to > from {
                out.push([from, to].map(|u| [(u + v) * D, (v - u) * D]));
            }
        }
    }
    out
}

/// The parts of a line outside the `rings`, cut in steps of `step`.
fn outside(line: &[Point], rings: &[&Ring], step: f64) -> Vec<Vec<Point>> {
    if rings.is_empty() {
        return vec![line.to_vec()];
    }
    let mut parts: Vec<Vec<Point>> = Vec::new();
    let mut part: Vec<Point> = Vec::new();
    let mut add = |p: Point| {
        if !rings.iter().any(|r| r.holds(p)) {
            part.push(p);
        } else if !part.is_empty() {
            parts.push(std::mem::take(&mut part));
        }
    };
    line.first().copied().into_iter().for_each(&mut add);
    for w in line.windows(2) {
        let n = (apart(w[0], w[1]) / step).ceil().max(1.0) as usize;
        for s in 1..=n {
            let t = s as f64 / n as f64;
            add([w[0][0] + (w[1][0] - w[0][0]) * t, w[0][1] + (w[1][1] - w[0][1]) * t]);
        }
    }
    parts.push(part);
    parts.retain(|p| p.len() >= 2);
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A metre a pixel and a unit, 1000 m a side.
    const PICTURE: Picture = Picture { centre: [500.0, 500.0], half: 500.0, ground_scale: 1.0, size: 1000.0 };

    fn line(points: &[Point], open: Option<bool>) -> Piste {
        Piste {
            colour: PisteColour::Red,
            line: Some(points.to_vec()),
            areas: None,
            also: None,
            tunnel: None,
            open,
            shut: false,
            item: None,
            resort: None,
        }
    }

    fn square(from: f64, to: f64, open: Option<bool>) -> Piste {
        let ring = vec![[from, from], [to, from], [to, to], [from, to], [from, from]];
        Piste { areas: Some(vec![ring]), line: None, ..line(&[], open) }
    }

    fn red() -> u32 {
        argb(look().pistes.red)
    }

    #[test]
    fn fills_the_open_stripes_the_closed_and_pales_the_unknown() {
        let along = [[100.0, 100.0], [100.0, 900.0]];
        let first = |open, others: Option<bool>| {
            let all = [line(&along, open), line(&[[500.0, 0.0], [500.0, 50.0]], others)];
            resort_shapes(&all, &PICTURE, 1.0).into_iter().find(|s| s.points[0] == 100.0).unwrap()
        };
        assert_eq!(first(Some(true), None).fill, red());
        assert_eq!(first(Some(false), None).fill, SNOW);
        assert_eq!(first(None, None).fill, red(), "with no status at all, as before");
        let faint = first(None, Some(true)).fill;
        assert!(faint != red() && faint != SNOW, "{faint:x}");
    }

    #[test]
    fn a_park_without_a_status_is_paler_than_an_open_one_but_not_as_pale_as_a_piste() {
        let fill = |colour, open| {
            let shapes = resort_shapes(
                &[Piste { colour, ..square(100.0, 200.0, open) }, line(&[[500.0, 0.0], [500.0, 50.0]], Some(true))],
                &PICTURE,
                1.0,
            );
            let of = shapes.iter().find(|s| s.area).expect("the area").fill;
            [of >> 16 & 255, of >> 8 & 255, of & 255].into_iter().min().unwrap_or(0)
        };
        let [open, unknown, piste] = [fill(PisteColour::Park, Some(true)), fill(PisteColour::Park, None), fill(PisteColour::Blue, None)];
        assert!(open < unknown && unknown < piste, "{open} {unknown} {piste}");
    }

    #[test]
    fn a_line_of_no_length_is_no_trouble() {
        for open in [None, Some(true), Some(false)] {
            for points in [&[][..], &[[100.0, 100.0]], &[[100.0, 100.0], [100.0, 100.0]]] {
                resort_shapes(&[line(points, open), line(&[[500.0, 0.0], [500.0, 50.0]], Some(true))], &PICTURE, 1.0);
            }
        }
    }

    #[test]
    fn stripes_stay_in_their_area() {
        let shapes = resort_shapes(&[square(100.0, 400.0, Some(false))], &PICTURE, 1.0);
        let stripes = &shapes[1..];
        assert!(stripes.len() > 10);
        assert!(stripes.iter().all(|s| s.fill == red() && s.points.iter().all(|&v| (100.0..=400.0).contains(&v))));
        // Up to the right, in a picture whose y goes down.
        assert!(stripes.iter().all(|s| s.points[2] > s.points[0] && s.points[3] < s.points[1]));
    }

    #[test]
    fn an_areas_holes_stay_empty() {
        let holed = |open| {
            let mut piste = square(100.0, 700.0, open);
            piste.areas.as_mut().unwrap().extend(square(300.0, 500.0, None).areas.unwrap());
            piste
        };
        let open = resort_shapes(&[holed(Some(true))], &PICTURE, 1.0);
        assert_eq!(open.len(), 1, "one shape, not the hole filled over it");
        assert_eq!((open[0].holes.len(), open[0].holes[0][0]), (1, 300.0));
        // A closed one's stripes stop at the hole, and a closed line in it is drawn.
        let across = line(&[[320.0, 400.0], [480.0, 400.0]], Some(false));
        let shapes = resort_shapes(&[holed(Some(false)), across], &PICTURE, 1.0);
        assert!(shapes.iter().any(|s| !s.area && s.fill == SNOW), "the line in the hole");
        let stripes = resort_shapes(&[holed(Some(false))], &PICTURE, 1.0);
        let in_hole = |x: f32, y: f32| x > 300.0 && x < 500.0 && y > 300.0 && y < 500.0;
        assert!(stripes[1..].iter().all(|s| (0..=20).all(|k| {
            let t = k as f32 / 20.0;
            !in_hole(s.points[0] + (s.points[2] - s.points[0]) * t, s.points[1] + (s.points[3] - s.points[1]) * t)
        })));
    }

    #[test]
    fn a_closed_line_stops_at_its_closed_area() {
        let through = line(&[[50.0, 250.0], [450.0, 250.0]], Some(false));
        let shapes = resort_shapes(&[square(100.0, 400.0, Some(false)), through], &PICTURE, 1.0);
        let bands: Vec<_> = shapes.iter().filter(|s| !s.area && s.fill == SNOW).collect();
        assert_eq!(bands.len(), 2);
        assert!(bands.iter().all(|s| s.points.iter().step_by(2).all(|&x| x <= 100.0 || x >= 400.0)));
    }

    #[test]
    fn chevrons_go_the_way_the_line_does_and_not_on_the_closed() {
        let down = line(&[[500.0, 100.0], [500.0, 700.0]], Some(true));
        let chevrons = |pistes: &[Piste]| -> Vec<Vec<f32>> {
            resort_shapes(pistes, &PICTURE, 1.0)
                .into_iter()
                .filter(|s| !s.area && s.points.len() == 6 && s.fill == SNOW)
                .map(|s| s.points)
                .collect()
        };
        let found = chevrons(std::slice::from_ref(&down));
        assert_eq!(found.len(), 5);
        assert!(found.iter().all(|p| p[3] > p[1] && p[3] > p[5]), "the tip further down than both arms");
        assert_eq!(chevrons(&[down.clone(), down.clone()]).len(), 5, "one line on another has its chevrons once");
        assert!(chevrons(&[Piste { open: Some(false), ..down.clone() }]).is_empty());
        assert!(chevrons(&[Piste { open: None, ..down }, square(50.0, 950.0, Some(false))]).is_empty(), "in a closed area");
    }

    #[test]
    fn a_curve_goes_through_every_point() {
        let points = [[100.0, 100.0], [200.0, 300.0], [500.0, 320.0], [520.0, 700.0]];
        let curved = Brush::new(&PICTURE, 1.0).curve(&points);
        assert!(curved.len() > points.len());
        assert!(points.iter().all(|p| curved.contains(p)));
        let straight = [[0.0, 0.0], [0.0, 100.0], [0.0, 300.0]];
        assert_eq!(Brush::new(&PICTURE, 1.0).curve(&straight), straight);
    }

    #[test]
    fn a_day_is_plain() {
        let shapes = day_shapes(&[line(&[[100.0, 100.0], [200.0, 300.0], [500.0, 320.0]], None)], &PICTURE);
        assert_eq!(shapes.len(), 1);
        assert_eq!(shapes[0].points.len(), 6);
    }
}
