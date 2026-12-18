//! The fantasy world's other kinds of lift, beside its rope chair, cabin and T-bar (fantasy.rs): a
//! platter and a J-bar on spools of rope, a rope tow on forked stakes, a belt of planks for the magic
//! carpet, a great timber cabin hauled up between trestle towers for the aerial tramway, and a wooden
//! carriage on a timber track for the funicular. In timber, stone, thatch, iron and rope. Each keeps
//! the measurements its realistic counterpart (realistic_lift.rs) is rigged to, so the same placing
//! fits every world.

use super::fantasy::{WOODEN_T_BAR, slab_roof};
use super::lift::{DragEnd, Hold, TBAR_EMPTY, TBAR_RIDDEN, TBAR_STRETCH_BELOW, TBAR_X, build_standing, cable_gap, cable_height, draw_drag};
use super::parts::FANTASY;
use super::scenery::SINK;
use super::shapes::{Mesh, Shapes, build, build_with};
use crate::lift_scene::{CARPET_HEIGHT, CARPET_PIECE, RAIL_HEIGHT, ROPE_TOW_GAP, ROPE_TOW_HEIGHT, TRACK_PIECE, TRAM_GAP, TRAM_HEIGHT};
use std::f64::consts::PI;

pub fn rope_platter() -> Mesh {
    build(|s| draw_drag(s, TBAR_EMPTY, &WOODEN_T_BAR, DragEnd::Platter))
}
/// You astride the leather disc, both hands on the staff.
pub fn ridden_rope_platter() -> Mesh {
    build_standing(
        |s| draw_drag(s, TBAR_RIDDEN, &WOODEN_T_BAR, DragEnd::Platter),
        &FANTASY,
        TBAR_STRETCH_BELOW,
        0.0,
        -cable_height(),
        Hold::Pole,
    )
}
pub fn rope_j_bar() -> Mesh {
    build(|s| draw_drag(s, TBAR_EMPTY, &WOODEN_T_BAR, DragEnd::JBar))
}
pub fn ridden_rope_j_bar() -> Mesh {
    build_standing(
        |s| draw_drag(s, TBAR_RIDDEN, &WOODEN_T_BAR, DragEnd::JBar),
        &FANTASY,
        TBAR_STRETCH_BELOW,
        TBAR_X,
        -cable_height(),
        Hold::Stem,
    )
}

/// A rope tow's post: a forked timber stake on a footing of stones, a wooden pulley in each fork, rope
/// lashed round where it forks. Built, as every pylon, with its foot cableHeight below the rope: the
/// lift's stretch brings it up to the snow.
fn draw_rope_tow_post(s: Shapes) {
    let foot = -cable_height();
    s.lathe([0.0, foot - 0.8, 0.0], [0.0, 1.0, 0.0], &[[0.0, 0.0], [2.0, 0.0], [2.0, 1.2], [1.3, 1.8], [0.0, 1.8]], "stone", 7);
    s.rod_n([0.0, foot, 0.0], [0.0, -2.6, 0.0], 0.75, "timber", 0.6, 7);
    s.ball_n([0.0, -2.8, 0.0], 0.95, "rope", PI, 8);
    for side in [-1.0, 1.0] {
        let x = side * ROPE_TOW_GAP;
        s.rod_n([side * 0.3, -2.8, 0.0], [x, -0.1, 0.0], 0.42, "timber", 0.38, 6);
        s.wheel([x, -0.6, 0.0], [1.0, 0.0, 0.0], 0.7, 0.28, "deadWood");
        s.ball([x, -0.6, 0.0], 0.28, "stoneDark");
    }
    // A strip of red cloth tied round it, to be seen in the snow.
    s.rod_n([0.0, -ROPE_TOW_HEIGHT + 2.2, 0.0], [0.0, -ROPE_TOW_HEIGHT + 3.4, 0.0], 0.72, "banner", 0.68, 7);
}
pub fn rope_tow_post() -> Mesh {
    build_with(-cable_height() + 1.0, 1.0, draw_rope_tow_post)
}

/// A rope tow's end, on the snow at the origin: a wooden wheel the rope turns round, flat at
/// ROPE_TOW_HEIGHT on a post; at the bottom, a capstan under a little thatched roof, which winds it.
fn draw_rope_tow_end(s: Shapes, winch: bool) {
    let y = ROPE_TOW_HEIGHT;
    s.lathe([0.0, -SINK, -0.8], [0.0, 1.0, 0.0], &[[0.0, 0.0], [1.8, 0.0], [1.8, 1.4], [0.0, 1.4]], "stone", 7);
    s.rod_n([0.0, 0.0, -0.8], [0.0, y - 0.4, -0.8], 0.8, "timber", 0.7, 7);
    let r = ROPE_TOW_GAP;
    s.lathe(
        [0.0, y, 0.0],
        [0.0, 1.0, 0.0],
        &[[r - 0.8, -0.5], [r + 0.3, -0.5], [r, 0.0], [r + 0.3, 0.5], [r - 0.8, 0.5], [r - 0.8, -0.5]],
        "timber",
        16,
    );
    for k in 0..6 {
        let a = f64::from(k) * PI / 3.0;
        s.rod_n([0.0, y, 0.0], [(r - 0.6) * a.cos(), y, (r - 0.6) * a.sin()], 0.28, "deadWood", 0.24, 5);
    }
    s.lathe([0.0, y - 0.6, 0.0], [0.0, 1.0, 0.0], &[[0.0, 0.0], [0.9, 0.0], [0.9, 1.0], [0.0, 1.3]], "stoneDark", 8);
    if winch {
        // The capstan: a drum on an upright axle, its bars out like spokes, under a roof on four posts.
        let at = [0.0, 0.0, -9.0];
        s.lathe(
            [at[0], 0.0, at[2]],
            [0.0, 1.0, 0.0],
            &[[0.0, 0.0], [1.8, 0.0], [1.4, 0.8], [1.4, 3.2], [1.8, 4.0], [0.0, 4.0]],
            "deadWood",
            12,
        );
        for k in 0..4 {
            let a = f64::from(k) * PI / 2.0 + PI / 4.0;
            s.rod_n([at[0], 3.4, at[2]], [at[0] + 4.2 * a.cos(), 3.4, at[2] + 4.2 * a.sin()], 0.3, "timber", 0.28, 5);
        }
        for x in [-4.4, 4.4] {
            for z in [-13.4, -4.6] {
                s.rod_n([x, -SINK, z], [x, 6.8, z], 0.45, "timber", 0.4, 6);
            }
        }
        slab_roof(s.turned(0.0, [0.0, 0.0, -9.0], 0.0), 5.6, 5.4, 6.4, 10.0, "thatch", 1.2);
        s.bx([3.6, 4.8, -4.9], [4.6, 6.2, -4.1], "lamp", 0.15);
    }
}
pub fn rope_tow_station() -> Mesh {
    build(|s| draw_rope_tow_end(s, true))
}
pub fn rope_tow_middle_station() -> Mesh {
    build(|s| draw_rope_tow_end(s, false))
}
/// You beside the rope, holding it: the origin is where your hands are on it.
pub fn ridden_rope_tow() -> Mesh {
    build_standing(|_| {}, &FANTASY, f64::NEG_INFINITY, 2.6, -ROPE_TOW_HEIGHT, Hold::Rope)
}

/// A piece of the belt of planks (the magic carpet's counterpart), CARPET_PIECE long and a little more,
/// its top at the origin, CARPET_HEIGHT over the snow: dark boards in a timber trough, a rope along each side on stubby posts.
fn draw_plank_belt(s: Shapes) {
    let (half, len) = (2.6, CARPET_PIECE / 2.0 + 0.3);
    s.bx([-half, -CARPET_HEIGHT - 0.3, -len], [half, 0.0, len], "deadWood", 0.1);
    for side in [-1.0, 1.0] {
        s.bx([side * half, -CARPET_HEIGHT - 0.3, -len], [side * (half + 0.8), 0.8, len], "timber", 0.25);
        for z in [-len + 1.0, len - 1.0] {
            s.rod_n([side * (half + 0.4), 0.6, z], [side * (half + 0.4), 2.6, z], 0.3, "timber", 0.28, 5);
        }
        s.rod_n([side * (half + 0.4), 2.4, -len], [side * (half + 0.4), 2.4, len], 0.16, "rope", 0.16, 5);
    }
}
pub fn plank_belt() -> Mesh {
    build(draw_plank_belt)
}

/// A plank across the belt, its top at the origin: the belt's planks move with it.
pub fn plank_belt_slat() -> Mesh {
    build(|s| s.bx([-2.3, -0.15, -0.35], [2.3, 0.08, 0.35], "timber", 0.03))
}

/// The belt's end, on the snow at the origin: a ramp of planks up to it behind (-z), and at the bottom a
/// lantern on a post.
fn draw_plank_belt_end(s: Shapes, lantern: bool) {
    let half = 3.4;
    s.bx_tilt([-half, 0.0, -6.0], [half, CARPET_HEIGHT, 0.4], "timber", 0.15, -CARPET_HEIGHT.atan2(6.0));
    for side in [-1.0, 1.0] {
        s.lathe([side * (half + 0.4), -SINK, -1.0], [0.0, 1.0, 0.0], &[[0.0, 0.0], [1.0, 0.0], [1.0, 1.4], [0.0, 1.6]], "stone", 6);
    }
    if lantern {
        s.rod_n([half + 1.8, -SINK, -2.0], [half + 1.8, 7.0, -2.0], 0.4, "timber", 0.35, 6);
        s.rod_n([half + 1.8, 6.6, -2.0], [half + 0.4, 6.6, -2.0], 0.18, "stoneDark", 0.18, 4);
        s.bx([half - 0.2, 4.4, -2.6], [half + 1.0, 6.0, -1.4], "lamp", 0.2);
        s.bx([half - 0.4, 5.8, -2.8], [half + 1.2, 6.2, -1.2], "stoneDark", 0.15);
    }
}
pub fn plank_belt_station() -> Mesh {
    build(|s| draw_plank_belt_end(s, true))
}
pub fn plank_belt_middle_station() -> Mesh {
    build(|s| draw_plank_belt_end(s, false))
}
/// You standing on the belt, the poles in your hands: the origin is the belt's top under your feet.
pub fn ridden_plank_belt() -> Mesh {
    build_standing(|_| {}, &FANTASY, f64::NEG_INFINITY, 0.0, 0.0, Hold::Poles)
}

/// The aerial tramway's cabin, as long and as low under its rope as the realistic one: a great timber
/// carriage of pulleys on the rope at the origin, iron arms down to a cabin built like the cottages,
/// plaster to the sill in a timber frame, open windows above, a slate roof, a lantern at each end.
/// You are in it, unseen, when you ride it: it is its own ridden carrier.
fn draw_rope_tram_cabin(s: Shapes) {
    let (w, d) = (9.0, 12.0);
    let (eave, ridge, sill, floor) = (-17.0, -12.0, -26.0, -33.0);
    s.bx([-2.0, -1.8, -8.5], [2.0, 1.0, 8.5], "timber", 0.5);
    for k in 0..4 {
        let z = -5.4 + 3.6 * f64::from(k);
        s.wheel([0.0, 0.2, z], [1.0, 0.0, 0.0], 1.3, 1.0, "deadWood");
        s.ball([0.0, 0.2, z], 0.5, "stoneDark");
    }
    for z in [-5.0, 5.0] {
        s.rod_n([0.0, -1.6, z], [0.0, ridge + 0.4, z * 0.6], 0.6, "stoneDark", 0.6, 6);
    }
    // The walls, the frame round them, the windows' posts.
    s.bx([-w, floor, -d], [w, sill, d], "plaster", 0.4);
    s.bx([-w - 0.35, floor - 0.6, -d - 0.35], [w + 0.35, floor + 0.8, d + 0.35], "timber", 0.3);
    s.bx([-w - 0.35, sill - 0.3, -d - 0.35], [w + 0.35, sill + 0.6, d + 0.35], "timber", 0.3);
    s.bx([-w - 0.35, eave - 0.6, -d - 0.35], [w + 0.35, eave + 0.3, d + 0.35], "timber", 0.3);
    for x in [-w, w] {
        for z in [-d, -d / 3.0, d / 3.0, d] {
            s.bx([x - 0.55, floor, z - 0.55], [x + 0.55, eave, z + 0.55], "timber", 0.2);
        }
        for (z0, z1) in [(-d, -d / 3.0), (d / 3.0, d)] {
            s.rod_n([x, floor + 0.8, z0], [x, sill, z1], 0.3, "timber", 0.3, 5); // a brace across the plaster
        }
    }
    for z in [-d, d] {
        for x in [-w / 2.0, 0.0, w / 2.0] {
            s.bx([x - 0.45, sill, z - 0.45], [x + 0.45, eave, z + 0.45], "timber", 0.15);
        }
        let (z0, z1) = if z > 0.0 { (d - 0.3, d + 0.1) } else { (-d - 0.1, -d + 0.3) };
        s.prism(&[[-w, eave], [w, eave], [0.0, ridge - 0.5]], z0, z1, "plaster");
        // A lantern on a bracket from each gable.
        let out = z.signum();
        s.rod_n([0.0, eave + 1.0, z + out * 0.2], [0.0, eave + 1.0, z + out * 2.0], 0.2, "stoneDark", 0.2, 4);
        s.bx([-0.6, eave - 1.0, z + out * 1.4 - 0.6], [0.6, eave + 0.6, z + out * 1.4 + 0.6], "lamp", 0.2);
    }
    slab_roof(s.turned(PI / 2.0, [0.0, 0.0, 0.0], 0.0), d + 1.2, w + 1.4, eave, ridge, "slate", 1.3);
    s.turned(PI / 2.0, [0.0, 0.0, 0.0], 0.0).bx([-d - 1.2, ridge + 0.2, -0.9], [d + 1.2, ridge + 1.4, 0.9], "stoneDark", 0.4);
    // The doors on both long sides, hung on iron.
    for x in [-w - 0.1, w + 0.1] {
        s.bx([x - 0.25, floor + 0.8, -2.4], [x + 0.25, sill - 0.6, 2.4], "timber", 0.2);
        for y in [floor + 1.6, sill - 2.0] {
            s.bx([x - 0.35, y, -2.2], [x + 0.35, y + 0.5, 0.8], "stoneDark", 0.1);
        }
    }
}
pub fn rope_tram_cabin() -> Mesh {
    build(draw_rope_tram_cabin)
}

/// The aerial tramway's tower: a tall timber trestle, four legs leaning in from stone footings, braced
/// in crosses, under a beam with a great pulley for each rope TRAM_GAP out, and a lantern. Its foot
/// stretches down to any height, as every pylon's.
fn draw_rope_tram_tower(s: Shapes) {
    let foot = -cable_height();
    let gap = cable_gap() * TRAM_GAP;
    let (lx, lz) = (5.0, 3.6);
    s.bx([-gap - 3.2, -5.4, -1.8], [gap + 3.2, -2.8, 1.8], "timber", 0.5);
    for side in [-1.0, 1.0] {
        let x = side * gap;
        s.rod_n([side * lx, -12.0, 0.0], [x, -5.2, 0.0], 0.6, "timber", 0.55, 6);
        s.bx([x - 1.15, -4.0, -1.4], [x - 0.7, -0.6, 1.4], "timber", 0.15);
        s.bx([x + 0.7, -4.0, -1.4], [x + 1.15, -0.6, 1.4], "timber", 0.15);
        s.wheel([x, -1.9, 0.0], [1.0, 0.0, 0.0], 1.9, 0.55, "deadWood");
        s.ball([x, -1.9, 0.0], 0.55, "stoneDark");
        s.ball_n([side * lx, -5.6, 0.0], 1.1, "rope", PI, 8); // lashed where the leg meets the beam
    }
    for x in [-lx, lx] {
        for z in [-lz, lz] {
            s.rod_n([x, -4.0, z], [x * 1.3, foot, z * 1.3], 0.75, "timber", 0.9, 7);
        }
    }
    for y in [-10.0, -18.0] {
        for (a, b) in [([-lx, -lz], [lx, -lz]), ([-lx, lz], [lx, lz]), ([-lx, -lz], [-lx, lz]), ([lx, -lz], [lx, lz])] {
            s.rod_n([a[0], y, a[1]], [b[0], y, b[1]], 0.4, "timber", 0.4, 5);
        }
    }
    for z in [-lz, lz] {
        s.rod_n([-lx, -10.0, z], [lx, -18.0, z], 0.35, "deadWood", 0.35, 5);
        s.rod_n([lx, -10.0, z], [-lx, -18.0, z], 0.35, "deadWood", 0.35, 5);
    }
    for x in [-lx * 1.3, lx * 1.3] {
        for z in [-lz * 1.3, lz * 1.3] {
            s.lathe([x, foot - 1.0, z], [0.0, 1.0, 0.0], &[[0.0, 0.0], [2.2, 0.0], [2.2, 2.0], [1.6, 2.8], [0.0, 2.8]], "stone", 7);
        }
    }
    s.rod_n([0.0, -5.4, 1.8], [0.0, -5.4, 3.4], 0.16, "stoneDark", 0.16, 4);
    s.bx([-0.6, -7.6, 2.8], [0.6, -6.0, 4.0], "lamp", 0.2);
}
pub fn rope_tram_tower() -> Mesh {
    build_with(-cable_height() + 3.5, 1.0, draw_rope_tram_tower)
}

/// The aerial tramway's station: a stone hall under thatch behind (-z) a timber-roofed bay the cabin stops
/// in, its floor at the cabin's, the ropes entering TRAM_HEIGHT times cableHeight up, TRAM_GAP each side.
fn draw_rope_tram_station(s: Shapes) {
    let y = cable_height() * TRAM_HEIGHT;
    let gap = cable_gap() * TRAM_GAP;
    let half = gap + 12.0;
    let top = y + 10.0;
    // The hall behind: stone, lit windows, a thatched roof with its ridge across.
    s.bx([-half - 0.6, -SINK, -45.0], [half + 0.6, 0.8, -13.0], "stoneDark", 0.6);
    s.bx([-half, 0.0, -44.0], [half, top, -14.0], "stone", 0.6);
    for x in [-half + 5.0, -half / 3.0, half / 3.0, half - 5.0] {
        s.bx([x - 1.6, y - 7.0, -44.4], [x + 1.6, y - 1.0, -43.8], "lamp", 0.2);
    }
    slab_roof(s.turned(0.0, [0.0, 0.0, -29.0], 0.0), half + 2.0, 17.6, top - 0.6, top + 11.0, "thatch", 2.0);
    s.bx([-half - 2.0, top + 10.4, -30.0], [half + 2.0, top + 11.8, -28.0], "thatchDark", 0.5);
    // The bay: timber-framed side walls, a stone floor at the cabin's doors, a roof of planks over it.
    for side in [-1.0, 1.0] {
        for z in [-13.0, 0.0, 13.0] {
            s.bx([side * half - 1.0, -SINK, z - 1.0], [side * half + 1.0, top, z + 1.0], "timber", 0.3);
        }
        s.bx([side * half - 0.5, 0.0, -13.0], [side * half + 0.5, top * 0.45, 13.0], "plaster", 0.3);
    }
    s.bx([-half, -SINK, -14.0], [half, y - 33.4, 12.0], "stone", 0.4);
    s.bx([-half - 1.6, top, -14.0], [half + 1.6, top + 1.4, 15.0], "timber", 0.5);
    slab_roof(s.turned(PI / 2.0, [0.0, 0.0, 0.5], 0.0), 15.0, half + 1.8, top + 1.0, top + 6.0, "slate", 1.2);
    // The ropes' anchors at the back of the bay: iron rings in stone blocks.
    for side in [-1.0, 1.0] {
        s.bx([side * gap - 2.2, y - 3.0, -15.0], [side * gap + 2.2, y + 2.4, -12.6], "stoneDark", 0.4);
        s.wheel([side * gap, y, -12.4], [0.0, 0.0, 1.0], 1.2, 0.3, "stoneDark");
    }
}
pub fn rope_tram_station() -> Mesh {
    build(draw_rope_tram_station)
}

/// The funicular's wooden carriage, its rails' top at the origin, along +z, tipped with the track: two
/// sets of iron-banded wheels, a timber body with a red band, open windows between the posts, a slate
/// roof, a lantern at each end.
fn draw_wooden_car(s: Shapes) {
    let (w, half) = (4.4, 11.0);
    for z in [-half * 0.65, half * 0.65] {
        s.bx([-3.0, 0.0, z - 3.0], [3.0, 1.8, z + 3.0], "timber", 0.3);
        for dz in [-1.6, 1.6] {
            s.wheel([0.0, 0.9, z + dz], [1.0, 0.0, 0.0], 0.95, 2.8, "deadWood");
            for x in [-2.85, 2.85] {
                s.wheel([x, 0.9, z + dz], [1.0, 0.0, 0.0], 1.0, 0.12, "stoneDark");
            }
        }
    }
    s.bx([-w, 1.8, -half], [w, 5.2, half], "timber", 0.6);
    s.bx([-w - 0.12, 4.2, -half - 0.12], [w + 0.12, 5.2, half + 0.12], "banner", 0.2);
    for k in 0..=4 {
        let z = -half + 0.5 + (2.0 * half - 1.0) * f64::from(k) / 4.0;
        for x in [-w + 0.4, w - 0.4] {
            s.bx([x - 0.4, 5.2, z - 0.4], [x + 0.4, 9.4, z + 0.4], "timber", 0.15);
        }
    }
    for side in [-1.0, 1.0] {
        s.bx([-w + 0.4, 5.2, side * half - 0.3], [w - 0.4, 9.4, side * half + 0.3], "plaster", 0.2);
        s.bx([-1.4, 6.2, side * (half + 0.2) - 0.2], [1.4, 8.6, side * (half + 0.2) + 0.2], "lamp", 0.2);
    }
    s.bx([-w - 0.3, 9.3, -half - 0.3], [w + 0.3, 9.9, half + 0.3], "timber", 0.2);
    slab_roof(s.turned(PI / 2.0, [0.0, 0.0, 0.0], 0.0), half + 0.8, w + 1.0, 9.6, 12.0, "slate", 0.9);
}
pub fn wooden_car() -> Mesh {
    build(draw_wooden_car)
}

/// A piece of the funicular's timber track, TRACK_PIECE long (a little more, to overlap the next), the
/// rails' top at the origin, RAIL_HEIGHT over the snow: a bed of stones, sleepers, and two timber rails shod with iron.
fn draw_wooden_track(s: Shapes) {
    let len = TRACK_PIECE / 2.0 + 0.3;
    s.bx([-3.8, -RAIL_HEIGHT - 0.6, -len], [3.8, -0.75, len], "stoneDark", 0.4);
    for k in 0..5 {
        let z = -len + 1.4 + f64::from(k) * (2.0 * len - 2.8) / 4.0;
        s.bx([-3.2, -0.85, z - 0.7], [3.2, -0.4, z + 0.7], "deadWood", 0.1);
    }
    for x in [-2.0, 2.0] {
        s.bx([x - 0.45, -0.5, -len], [x + 0.45, -0.12, len], "timber", 0.08);
        s.bx([x - 0.3, -0.15, -len], [x + 0.3, 0.0, len], "stoneDark", 0.04);
    }
}
pub fn wooden_track() -> Mesh {
    build(draw_wooden_track)
}

/// The funicular's station, on the ground at the origin: a stone platform beside the track, a long
/// thatched shed on timber posts over the carriage stopped there (along +z), and a cottage behind.
fn draw_wooden_rail_station(s: Shapes) {
    s.bx([-12.0, -SINK, -40.0], [12.0, 1.4, 16.0], "stone", 0.4);
    // The cottage behind: plaster in a timber frame, lit windows, thatch.
    s.bx([-13.6, -SINK, -46.6], [13.6, 0.8, -21.4], "stoneDark", 0.5);
    s.bx([-13.0, 0.0, -46.0], [13.0, 14.0, -22.0], "plaster", 0.4);
    for x in [-13.0, 0.0, 13.0] {
        for z in [-46.0, -22.0] {
            s.bx([x - 0.6, 0.4, z - 0.6], [x + 0.6, 14.2, z + 0.6], "timber", 0.2);
        }
    }
    s.bx([-13.0, 6.6, -22.4], [13.0, 7.4, -21.6], "timber", 0.15);
    for x in [-7.0, 7.0] {
        s.bx([x - 1.8, 8.4, -22.3], [x + 1.8, 11.4, -21.7], "lamp", 0.2);
        s.bx([x - 1.8, 8.4, -46.3], [x + 1.8, 11.4, -45.7], "lamp", 0.2);
    }
    s.bx([-2.0, 0.4, -22.3], [2.0, 6.4, -21.5], "timber", 0.3); // the door
    slab_roof(s.turned(0.0, [0.0, 0.0, -34.0], 0.0), 15.0, 13.6, 13.6, 22.0, "thatch", 1.8);
    s.bx([-15.0, 21.4, -35.0], [15.0, 22.6, -33.0], "thatchDark", 0.5);
    // The shed over the track.
    for x in [-11.0, 11.0] {
        for z in [-18.0, -4.0, 10.0] {
            s.lathe([x, 1.0, z], [0.0, 1.0, 0.0], &[[0.0, 0.0], [1.3, 0.0], [1.3, 1.0], [0.0, 1.2]], "stone", 6);
            s.rod_n([x, 1.4, z], [x, 14.0, z], 0.7, "timber", 0.6, 7);
        }
        s.bx([x - 0.6, 13.4, -21.0], [x + 0.6, 14.6, 14.0], "timber", 0.25);
    }
    slab_roof(s.turned(PI / 2.0, [0.0, 0.0, -3.5], 0.0), 18.0, 13.6, 14.2, 19.0, "thatch", 1.6);
}
pub fn wooden_rail_station() -> Mesh {
    build(draw_wooden_rail_station)
}
