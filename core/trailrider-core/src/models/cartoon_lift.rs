//! The cartoon world's other kinds of lift, beside its chair, gondola and T-bar (lift.rs): a platter,
//! a J-bar, a rope tow, a magic carpet, an aerial tramway and a funicular. Chunky, in the steel lift's
//! colors: blue towers, red crossarms and roofs, cream walls, snow on top. Each keeps the measurements
//! its realistic counterpart (realistic_lift.rs) is rigged to: the drag lifts' strap, the rope tow's
//! rope ROPE_TOW_HEIGHT over the snow, the carpet's belt, the tramway's cabin and ropes, the
//! funicular's rails, so the same placing fits every world.

use super::lift::{
    DragEnd, Hold, STEEL_T_BAR, TBAR_EMPTY, TBAR_RIDDEN, TBAR_STRETCH_BELOW, TBAR_X, build_standing, cable_gap, cable_height, draw_drag,
};
use super::parts::MODERN;
use super::shapes::{Mesh, Shapes, build, build_with};
use crate::lift_scene::{CARPET_HEIGHT, CARPET_PIECE, RAIL_HEIGHT, ROPE_TOW_GAP, ROPE_TOW_HEIGHT, TRACK_PIECE, TRAM_GAP, TRAM_HEIGHT};

pub fn platter() -> Mesh {
    build(|s| draw_drag(s, TBAR_EMPTY, &STEEL_T_BAR, DragEnd::Platter))
}
/// You astride the disc, both hands on the pole.
pub fn ridden_platter() -> Mesh {
    build_standing(
        |s| draw_drag(s, TBAR_RIDDEN, &STEEL_T_BAR, DragEnd::Platter),
        &MODERN,
        TBAR_STRETCH_BELOW,
        0.0,
        -cable_height(),
        Hold::Pole,
    )
}
pub fn j_bar() -> Mesh {
    build(|s| draw_drag(s, TBAR_EMPTY, &STEEL_T_BAR, DragEnd::JBar))
}
pub fn ridden_j_bar() -> Mesh {
    build_standing(
        |s| draw_drag(s, TBAR_RIDDEN, &STEEL_T_BAR, DragEnd::JBar),
        &MODERN,
        TBAR_STRETCH_BELOW,
        TBAR_X,
        -cable_height(),
        Hold::Stem,
    )
}

/// A rope tow's post: a stout blue post on a concrete foot, a red crossarm with a pulley under each line
/// of the rope, and a yellow band to be seen in the snow. Built, as every pylon, with its foot
/// cableHeight below the rope: the lift's stretch brings it up to the snow.
fn draw_tow_post(s: Shapes) {
    let foot = -cable_height();
    s.lathe([0.0, foot - 0.8, 0.0], [0.0, 1.0, 0.0], &[[0.0, 0.0], [2.2, 0.0], [2.2, 1.2], [1.5, 1.8], [0.0, 1.8]], "concrete", 10);
    s.rod_n([0.0, foot, 0.0], [0.0, -0.9, 0.0], 0.75, "tower", 0.65, 10);
    s.bx([-ROPE_TOW_GAP - 0.9, -1.9, -0.5], [ROPE_TOW_GAP + 0.9, -1.0, 0.5], "crossarm", 0.3);
    for side in [-1.0, 1.0] {
        s.wheel([side * ROPE_TOW_GAP, -0.6, 0.0], [1.0, 0.0, 0.0], 0.75, 0.3, "wheel");
        s.ball([side * ROPE_TOW_GAP, -0.6, 0.0], 0.3, "steel");
    }
    s.rod_n([0.0, -ROPE_TOW_HEIGHT + 2.0, 0.0], [0.0, -ROPE_TOW_HEIGHT + 3.6, 0.0], 0.8, "tbar", 0.8, 10);
}
pub fn tow_post() -> Mesh {
    build_with(-cable_height() + 1.0, 1.0, draw_tow_post)
}

/// A rope tow's end, on the snow at the origin: the wheel the rope turns round, flat at ROPE_TOW_HEIGHT on
/// a post, and at the bottom the motor's hut, a little house with a red roof.
fn draw_tow_end(s: Shapes, motor: bool) {
    let y = ROPE_TOW_HEIGHT;
    s.lathe([0.0, -0.8, -0.8], [0.0, 1.0, 0.0], &[[0.0, 0.0], [1.8, 0.0], [1.8, 1.2], [0.0, 1.2]], "concrete", 10);
    s.rod_n([0.0, 0.0, -0.8], [0.0, y - 0.5, -0.8], 0.8, "tower", 0.7, 10);
    let r = ROPE_TOW_GAP;
    s.lathe(
        [0.0, y, 0.0],
        [0.0, 1.0, 0.0],
        &[[r - 0.7, -0.5], [r + 0.3, -0.5], [r, 0.0], [r + 0.3, 0.5], [r - 0.7, 0.5], [r - 0.7, -0.5]],
        "wheel",
        20,
    );
    for k in 0..4 {
        let a = f64::from(k) * std::f64::consts::FRAC_PI_2;
        s.rod([0.0, y, 0.0], [(r - 0.6) * a.cos(), y, (r - 0.6) * a.sin()], 0.3, "crossarm");
    }
    s.lathe([0.0, y - 0.7, 0.0], [0.0, 1.0, 0.0], &[[0.0, 0.0], [1.1, 0.0], [1.1, 1.0], [0.5, 1.5], [0.0, 1.5]], "crossarm", 10);
    if motor {
        let (x0, x1, z0, z1) = (-4.0, 4.0, -12.0, -5.0);
        s.bx([x0 - 0.5, -2.0, z0 - 0.5], [x1 + 0.5, 0.2, z1 + 0.5], "concrete", 0.6);
        s.bx([x0, 0.0, z0], [x1, 6.0, z1], "wall", 0.5);
        s.bx([-1.2, 0.2, z1 - 0.2], [1.2, 4.6, z1 + 0.3], "deck", 0.3); // the door
        s.bx([x1 - 0.2, 2.6, z0 + 1.6], [x1 + 0.3, 4.8, z1 - 1.6], "window", 0.2);
        s.prism(&[[x0 - 1.2, 5.8], [x1 + 1.2, 5.8], [0.0, 9.4]], z0 - 1.0, z1 + 1.0, "roof");
        s.prism(&[[-2.2, 7.9], [2.2, 7.9], [0.0, 9.8]], z0 - 1.1, z1 + 1.1, "snow");
    }
}

pub fn tow_station() -> Mesh {
    build(|s| draw_tow_end(s, true))
}
pub fn tow_middle_station() -> Mesh {
    build(|s| draw_tow_end(s, false))
}
/// You beside the rope, holding it: the origin is where your hands are on it.
pub fn ridden_tow() -> Mesh {
    build_standing(|_| {}, &MODERN, f64::NEG_INFINITY, 2.6, -ROPE_TOW_HEIGHT, Hold::Rope)
}

/// A piece of a magic carpet, CARPET_PIECE long (a little more, to overlap the next): the dark belt, its
/// top at the origin, CARPET_HEIGHT over the snow, between blue side walls topped with a yellow rail.
fn draw_carpet_piece(s: Shapes) {
    let (half, len) = (2.6, CARPET_PIECE / 2.0 + 0.3);
    s.bx([-half, -CARPET_HEIGHT - 0.3, -len], [half, 0.0, len], "wheel", 0.15);
    for side in [-1.0, 1.0] {
        s.bx([side * half, -CARPET_HEIGHT - 0.3, -len], [side * (half + 0.9), 0.9, len], "tower", 0.3);
        s.bx([side * (half + 0.05), 0.8, -len], [side * (half + 0.85), 1.4, len], "tbar", 0.25);
    }
}
pub fn carpet_piece() -> Mesh {
    build(draw_carpet_piece)
}

/// A rib across the carpet's belt, its top at the origin: the belt's ribs move with it.
pub fn carpet_rib() -> Mesh {
    build(|s| s.bx([-2.3, -0.15, -0.25], [2.3, 0.08, 0.25], "steel", 0.03))
}

/// A magic carpet's end, on the snow at the origin: a ramp up to the belt behind it (-z), and at the
/// bottom a post with a big red button box.
fn draw_carpet_end(s: Shapes, controls: bool) {
    let half = 3.4;
    s.bx_tilt([-half, 0.0, -6.0], [half, CARPET_HEIGHT, 0.4], "concrete", 0.2, -CARPET_HEIGHT.atan2(6.0));
    s.bx([-half - 0.6, 0.0, -1.2], [half + 0.6, CARPET_HEIGHT + 0.6, 0.6], "tower", 0.3);
    s.bx([-half + 0.4, CARPET_HEIGHT + 0.5, -1.0], [half - 0.4, CARPET_HEIGHT + 0.8, 0.4], "tbar", 0.1);
    if controls {
        s.rod_n([half + 1.8, 0.0, -2.0], [half + 1.8, 6.0, -2.0], 0.5, "tower", 0.5, 8);
        s.bx([half + 0.8, 5.0, -2.9], [half + 2.8, 7.6, -1.1], "crossarm", 0.4);
        s.ball([half + 1.8, 6.4, -0.9], 0.55, "tbar");
    }
}
pub fn carpet_station() -> Mesh {
    build(|s| draw_carpet_end(s, true))
}
pub fn carpet_middle_station() -> Mesh {
    build(|s| draw_carpet_end(s, false))
}
/// You standing on the belt, the poles in your hands: the origin is the belt's top under your feet.
pub fn ridden_carpet() -> Mesh {
    build_standing(|_| {}, &MODERN, f64::NEG_INFINITY, 0.0, 0.0, Hold::Poles)
}

/// An aerial tramway's big cabin, as long and as low under its rope as the realistic one: a carriage on
/// the rope at the origin, a hanger in two arms to a railed roof, a red body with a cream band, big
/// windows all round. You are in it, unseen, when you ride it: it is its own ridden carrier.
fn draw_tram_cabin(s: Shapes) {
    let (w, d) = (9.0, 12.0);
    let (roof, sill, floor) = (-14.0, -26.0, -33.0);
    s.bx([-2.0, -1.8, -8.5], [2.0, 1.2, 8.5], "wheel", 0.6);
    for k in 0..4 {
        s.wheel([0.0, 0.3, -5.4 + 3.6 * f64::from(k)], [1.0, 0.0, 0.0], 1.4, 1.1, "steel");
    }
    for z in [-5.0, 5.0] {
        s.rod([0.0, -1.6, z], [0.0, roof + 2.0, z * 0.5], 1.0, "steel");
    }
    s.bx([-2.4, roof + 1.0, -4.4], [2.4, roof + 2.6, 4.4], "crossarm", 0.5);
    // The roof, its railing, the windows between the pillars, the body and its band.
    s.bx([-w - 0.4, roof - 0.8, -d - 0.4], [w + 0.4, roof + 1.4, d + 0.4], "cabin", 1.6);
    for x in [-w + 0.6, w - 0.6] {
        s.bx([x - 0.25, roof + 1.4, -d + 0.6], [x + 0.25, roof + 3.0, d - 0.6], "steel", 0.1);
    }
    s.bx([-w + 0.2, sill, -d + 0.2], [w - 0.2, roof - 0.5, d - 0.2], "glass", 1.0);
    for x in [-w + 0.5, w - 0.5] {
        for z in [-d + 0.5, -d / 3.0, d / 3.0, d - 0.5] {
            s.bx([x - 0.6, sill, z - 0.6], [x + 0.6, roof, z + 0.6], "cabin", 0.3);
        }
    }
    s.bx([-w, floor, -d], [w, sill, d], "cabin", 1.6);
    s.bx([-w - 0.15, sill - 2.4, -d - 0.15], [w + 0.15, sill - 1.2, d + 0.15], "wall", 0.4);
    s.bx([-w + 0.8, floor - 1.2, -d + 0.8], [w - 0.8, floor + 0.2, d - 0.8], "wheel", 0.5);
    for x in [-w - 0.15, w + 0.15] {
        s.bx([x - 0.12, floor + 0.6, -2.4], [x + 0.12, sill - 2.8, 2.4], "wheel", 0.08);
    }
}
pub fn tram_cabin() -> Mesh {
    build(draw_tram_cabin)
}

/// An aerial tramway's tower: four blue legs splaying to concrete feet, braced, under a red head with a
/// shoe for each rope TRAM_GAP out. Its foot stretches down to any height, as every pylon's.
fn draw_tram_tower(s: Shapes) {
    let foot = -cable_height();
    let gap = cable_gap() * TRAM_GAP;
    let (lx, lz) = (5.0, 3.6);
    s.bx([-gap - 3.2, -5.2, -2.4], [gap + 3.2, -2.2, 2.4], "crossarm", 0.6);
    for side in [-1.0, 1.0] {
        let x = side * gap;
        s.bx([x - 1.2, -2.4, -6.4], [x + 1.2, -0.6, 6.4], "wheel", 0.5);
        s.rod_n([side * lx, -12.0, 0.0], [x, -5.0, 0.0], 0.75, "tower", 0.75, 8);
    }
    for x in [-lx, lx] {
        for z in [-lz, lz] {
            s.rod_n([x, -3.0, z], [x * 1.3, foot, z * 1.3], 0.85, "tower", 1.0, 10);
        }
    }
    for y in [-8.0, -16.0] {
        for (a, b) in [([-lx, -lz], [lx, -lz]), ([-lx, lz], [lx, lz]), ([-lx, -lz], [-lx, lz]), ([lx, -lz], [lx, lz])] {
            s.rod([a[0], y, a[1]], [b[0], y, b[1]], 0.45, "tower");
        }
    }
    for z in [-lz, lz] {
        s.rod([-lx, -8.0, z], [lx, -16.0, z], 0.4, "tower");
        s.rod([lx, -8.0, z], [-lx, -16.0, z], 0.4, "tower");
    }
    for x in [-lx * 1.3, lx * 1.3] {
        for z in [-lz * 1.3, lz * 1.3] {
            s.lathe([x, foot - 1.0, z], [0.0, 1.0, 0.0], &[[0.0, 0.0], [2.0, 0.0], [2.0, 1.6], [1.4, 2.2], [0.0, 2.2]], "concrete", 10);
        }
    }
    s.ball([0.0, -1.6, 0.0], 0.9, "crossarm"); // a beacon on top
}
pub fn tram_tower() -> Mesh {
    build_with(-cable_height() + 3.5, 1.0, draw_tram_tower)
}

/// An aerial tramway's station: a big cream hall with windows and a red roof behind (-z) the roofed bay
/// the cabin stops in, its floor at the cabin's, the ropes entering TRAM_HEIGHT times cableHeight up,
/// TRAM_GAP each side of the middle.
fn draw_tram_station(s: Shapes) {
    let y = cable_height() * TRAM_HEIGHT;
    let gap = cable_gap() * TRAM_GAP;
    let half = gap + 12.0;
    let top = y + 10.0;
    // The hall behind.
    s.bx([-half - 0.6, -3.0, -45.0], [half + 0.6, 0.4, -13.0], "concrete", 0.8);
    s.bx([-half, 0.0, -44.0], [half, top, -14.0], "wall", 0.8);
    for x in [-half + 5.0, -half / 3.0, half / 3.0, half - 5.0] {
        s.bx([x - 2.4, y - 8.0, -44.4], [x + 2.4, y, -43.8], "window", 0.3);
    }
    for side in [-1.0, 1.0] {
        s.bx([side * half - 0.3, y - 8.0, -38.0], [side * half + 0.3, y, -20.0], "window", 0.3);
    }
    s.prism(&[[-half - 2.0, top - 0.4], [half + 2.0, top - 0.4], [0.0, top + 9.0]], -46.0, -12.0, "roof");
    s.prism(&[[-6.0, top + 6.0], [6.0, top + 6.0], [0.0, top + 9.6]], -46.2, -11.8, "snow");
    // The bay: blue side walls, a floor at the cabin's doors, a flat red roof with snow on it.
    for side in [-1.0, 1.0] {
        s.bx([side * half - 1.4, -3.0, -14.0], [side * half + 1.4, top, 14.0], "tower", 0.6);
    }
    s.bx([-half, -3.0, -14.0], [half, y - 33.4, 12.0], "concrete", 0.5);
    s.bx([-half - 1.8, top, -14.0], [half + 1.8, top + 2.6, 16.0], "roof", 0.8);
    s.bx([-half - 0.6, top + 2.4, -13.0], [half + 0.6, top + 3.4, 15.0], "snow", 0.6);
    // The ropes' anchors at the back of the bay.
    for side in [-1.0, 1.0] {
        s.bx([side * gap - 2.2, y - 3.0, -15.0], [side * gap + 2.2, y + 2.4, -12.6], "crossarm", 0.4);
    }
}
pub fn tram_station() -> Mesh {
    build(draw_tram_station)
}

/// A funicular's car, its rails' top at the origin, along +z, tipped with the track: two bogies, a red
/// body with a cream band, big windows, a rounded roof, a lamp at each end.
fn draw_funicular_car(s: Shapes) {
    let (w, half) = (4.4, 11.0);
    for z in [-half * 0.65, half * 0.65] {
        s.bx([-3.0, 0.0, z - 3.0], [3.0, 2.0, z + 3.0], "wheel", 0.4);
        for dz in [-1.6, 1.6] {
            s.wheel([0.0, 0.9, z + dz], [1.0, 0.0, 0.0], 0.9, 2.8, "wheel");
        }
    }
    s.bx([-w, 1.8, -half], [w, 5.4, half], "cabin", 1.0);
    s.bx([-w - 0.15, 4.4, -half - 0.15], [w + 0.15, 5.4, half + 0.15], "wall", 0.3);
    s.bx([-w + 0.15, 5.4, -half + 0.15], [w - 0.15, 9.4, half - 0.15], "glass", 0.6);
    for k in 0..=4 {
        let z = -half + 0.5 + (2.0 * half - 1.0) * f64::from(k) / 4.0;
        for x in [-w + 0.4, w - 0.4] {
            s.bx([x - 0.45, 5.4, z - 0.45], [x + 0.45, 9.6, z + 0.45], "cabin", 0.2);
        }
    }
    s.bx([-w - 0.3, 9.4, -half - 0.3], [w + 0.3, 11.0, half + 0.3], "cabin", 1.0);
    s.bx([-w + 0.6, 10.8, -half + 1.0], [w - 0.6, 11.6, half - 1.0], "snow", 0.4);
    for side in [-1.0, 1.0] {
        s.ball([0.0, 3.4, side * (half + 0.1)], 0.75, "tbar");
    }
}
pub fn funicular_car() -> Mesh {
    build(draw_funicular_car)
}

/// A piece of a funicular's track, TRACK_PIECE long (a little more, to overlap the next), the rails' top
/// at the origin, RAIL_HEIGHT over the snow: grey ballast, wooden sleepers and two steel rails.
fn draw_track_piece(s: Shapes) {
    let len = TRACK_PIECE / 2.0 + 0.3;
    s.bx([-3.8, -RAIL_HEIGHT - 0.6, -len], [3.8, -0.75, len], "concrete", 0.4);
    for k in 0..5 {
        let z = -len + 1.4 + f64::from(k) * (2.0 * len - 2.8) / 4.0;
        s.bx([-3.2, -0.85, z - 0.7], [3.2, -0.4, z + 0.7], "deck", 0.1);
    }
    for x in [-2.0, 2.0] {
        s.bx([x - 0.4, -0.5, -len], [x + 0.4, 0.0, len], "steel", 0.08);
    }
}
pub fn track_piece() -> Mesh {
    build(draw_track_piece)
}

/// A funicular's station, on the ground at the origin: a platform beside the track, a hall on blue
/// pillars over the car stopped there (along +z), and a cream house behind, both under red roofs.
fn draw_rail_station(s: Shapes) {
    s.bx([-12.0, -2.0, -40.0], [12.0, 1.4, 16.0], "concrete", 0.4);
    s.bx([-13.0, -2.0, -46.0], [13.0, 18.0, -22.0], "wall", 0.8);
    s.bx([-2.2, 1.4, -22.4], [2.2, 9.0, -21.6], "deck", 0.3); // the door
    for x in [-8.0, 8.0] {
        s.bx([x - 2.4, 9.0, -46.4], [x + 2.4, 14.0, -45.8], "window", 0.3);
        s.bx([x - 2.4, 9.0, -22.4], [x + 2.4, 14.0, -21.8], "window", 0.3);
    }
    s.prism(&[[-15.0, 17.6], [15.0, 17.6], [0.0, 27.0]], -48.0, -20.0, "roof");
    s.prism(&[[-5.0, 23.8], [5.0, 23.8], [0.0, 27.6]], -48.2, -19.8, "snow");
    for x in [-11.0, 11.0] {
        for z in [-18.0, -4.0, 10.0] {
            s.rod_n([x, 1.4, z], [x, 15.0, z], 0.9, "tower", 0.9, 10);
        }
    }
    s.bx_tilt([-13.4, 15.0, -22.0], [13.4, 17.2, 17.0], "roof", 0.8, 0.04);
    s.bx([-12.0, 17.0, -21.0], [12.0, 18.0, 16.0], "snow", 0.5);
}
pub fn rail_station() -> Mesh {
    build(draw_rail_station)
}
