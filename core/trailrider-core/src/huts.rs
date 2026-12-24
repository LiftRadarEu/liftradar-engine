//! The huts and restaurants along the pistes, out of all the places to eat round a resort (`towns::eateries`): those a
//! skier can stop at, not a village's every restaurant.

use crate::towns::EateryAt;

/// On the mountain, this near a piste or a lift's station; in a village, right by the piste.
const NEAR_M: f64 = 200.0;
const NEAR_IN_VILLAGE_M: f64 = 50.0;
/// A hut's house, times a village's usual one.
pub const HUT_SIZE: f64 = 1.25;
/// The slope a hut looks down is taken over this far each way.
const SLOPE_M: f64 = 15.0;

fn to_segment([x, z]: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dz * dz;
    let t = if len2 == 0.0 { 0.0 } else { (((x - a[0]) * dx + (z - a[1]) * dz) / len2).clamp(0.0, 1.0) };
    (x - a[0] - dx * t).hypot(z - a[1] - dz * t)
}

/// Those near one of the `lines` (the pistes' and their areas' edges) or `stations`, all in ground metres.
pub fn along_pistes(eateries: Vec<EateryAt>, lines: &[Vec<[f64; 2]>], stations: &[[f64; 2]]) -> Vec<EateryAt> {
    let is_near = |e: &EateryAt| {
        let at = [e.x, e.z];
        let near = if e.in_village { NEAR_IN_VILLAGE_M } else { NEAR_M };
        (!e.in_village && stations.iter().any(|s| (s[0] - e.x).hypot(s[1] - e.z) < near))
            || lines.iter().any(|line| line.windows(2).any(|ab| to_segment(at, ab[0], ab[1]) < near))
    };
    eateries.into_iter().filter(is_near).collect()
}

/// Which way the house of a hut at x, z faces (as an instance's yaw): down the slope.
pub fn hut_yaw(x: f64, z: f64, ground: impl Fn([f64; 2]) -> f64) -> f64 {
    let down_x = ground([x - SLOPE_M, z]) - ground([x + SLOPE_M, z]);
    let down_z = ground([x, z - SLOPE_M]) - ground([x, z + SLOPE_M]);
    // Its front is the model's z, which the engines turn to (sin yaw, cos yaw).
    down_x.atan2(down_z)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::towns::EateryKind;

    fn eatery(name: &str, x: f64, z: f64, in_village: bool) -> EateryAt {
        EateryAt { name: name.into(), kind: EateryKind::Hut, x, z, in_village }
    }

    #[test]
    fn keeps_what_is_along_the_pistes_and_in_a_village_only_what_is_right_by_one() {
        let all = vec![
            eatery("by the piste", 500.0, 150.0, false),
            eatery("far", 500.0, 400.0, false),
            eatery("at the lift", 3000.0, 100.0, false),
            eatery("in the village", 500.0, 100.0, true),
            eatery("at the village slope", 500.0, 30.0, true),
            eatery("village lift", 3000.0, 100.0, true),
        ];
        let kept = along_pistes(all, &[vec![[0.0, 0.0], [1000.0, 0.0]]], &[[3000.0, 0.0]]);
        assert_eq!(kept.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["by the piste", "at the lift", "at the village slope"]);
    }

    #[test]
    fn a_hut_looks_down_the_slope() {
        let yaw = hut_yaw(0.0, 0.0, |[x, _]| -x); // down to the east
        assert!((yaw - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
    }
}
