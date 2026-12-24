//! The alpine map (docs/alpine-plan.md): a resort on its real terrain with its real forest, from the pack
//! tools/alpine/pack.py makes of it. What the web's and the phones' engines share: what each quality loads and draws
//! (here), reading a pack (`pack`), a ski day's land in place of one (`day`), planting its trees (`forest`), and what of it all a camera sees (`view`).

pub mod day;
pub mod forest;
pub mod pack;
pub mod view;

use serde::{Deserialize, Serialize};

/// How much of the alpine map a device loads and draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    Low,
    Medium,
    High,
}

/// What a quality loads (metres between points) and draws.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tier {
    /// The heights file; finer than `grid`, it only sharpens the light.
    pub heights: u32,
    /// The land's own grid, which the core stands everything on.
    pub grid: u32,
    pub cover: u32,
    pub far: u32,
    /// Texels a side of the near light map, times the grid's points.
    pub light: u32,
    /// The land drawn at every point nearer than this, at every second one twice as far, and so on.
    pub lod_m: f64,
    /// Trees stand this far from the camera; past it the forest is painted on the land.
    pub trees_m: f64,
    /// Closer than this they are the finer model.
    pub fine_trees_m: f64,
    /// Metres between trees, about.
    pub tree_step_m: f64,
    /// The pistes' picture, pixels a side.
    pub piste_px: u32,
    /// Device pixels a density-independent pixel, at most.
    pub dpr: f64,
}

const HIGH: Tier = Tier {
    heights: 5,
    grid: 10,
    cover: 10,
    far: 60,
    light: 2,
    lod_m: 1800.0,
    trees_m: 4500.0,
    fine_trees_m: 700.0,
    tree_step_m: 6.5,
    piste_px: 4096,
    dpr: 2.0,
};
const MEDIUM: Tier = Tier {
    heights: 10,
    grid: 10,
    cover: 10,
    far: 120,
    light: 1,
    lod_m: 1000.0,
    trees_m: 3200.0,
    fine_trees_m: 300.0,
    tree_step_m: 8.0,
    piste_px: 4096,
    dpr: 2.0,
};
const LOW: Tier = Tier {
    heights: 20,
    grid: 20,
    cover: 20,
    far: 120,
    light: 1,
    lod_m: 1000.0,
    trees_m: 2200.0,
    fine_trees_m: 0.0,
    tree_step_m: 11.0,
    piste_px: 2048,
    dpr: 1.5,
};

impl Quality {
    pub fn from_name(name: &str) -> Option<Quality> {
        match name {
            "low" => Some(Quality::Low),
            "medium" => Some(Quality::Medium),
            "high" => Some(Quality::High),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Quality::Low => "low",
            Quality::Medium => "medium",
            Quality::High => "high",
        }
    }

    pub fn tier(self) -> Tier {
        match self {
            Quality::Low => LOW,
            Quality::Medium => MEDIUM,
            Quality::High => HIGH,
        }
    }

    /// The next one down; none under the lowest.
    pub fn below(self) -> Option<Quality> {
        match self {
            Quality::Low => None,
            Quality::Medium => Some(Quality::Low),
            Quality::High => Some(Quality::Medium),
        }
    }

    /// A guess for a device from what it says of itself: its memory (GB) and cores, where it says, whether it's a
    /// phone or a tablet, and whether it's Apple's, which all are quick enough for `Medium` whatever they say.
    pub fn guess(memory_gb: Option<f64>, cores: Option<u32>, touch: bool, apple: bool) -> Quality {
        if memory_gb.is_some_and(|gb| gb <= 4.0) || (!apple && cores.unwrap_or(4) <= 4) {
            Quality::Low
        } else if touch {
            Quality::Medium
        } else {
            Quality::High
        }
    }
}

/// Frames longer than this and it draws less.
const SLOW_MS: f64 = 30.0;
/// This many frames a judgement.
const PACED: usize = 45;
const LEAST_DETAIL: f64 = 0.33;

/// How long the map's frames take while the camera moves: too long, and it draws less, down to a third; still too
/// long there, and the next visit should take the quality below.
#[derive(Clone, Debug)]
pub struct Pace {
    times: Vec<f64>,
    detail: f64,
}

/// What `Pace` makes of the last frames.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paced {
    /// The middle one of their times.
    pub frame_ms: f64,
    /// How much of the tier's detail to draw from now on, 1 all of it (`view`).
    pub detail: f64,
    /// It's slow with the least drawn: the quality below, the next time.
    pub too_much: bool,
}

impl Default for Pace {
    fn default() -> Pace {
        Pace { times: Vec::with_capacity(PACED), detail: 1.0 }
    }
}

impl Pace {
    /// A frame that took `ms` with the camera moving; every so many, what it makes of them. `keep`: the quality was
    /// asked for, so it's measured only.
    pub fn frame(&mut self, ms: f64, keep: bool) -> Option<Paced> {
        self.times.push(ms);
        if self.times.len() < PACED {
            return None;
        }
        self.times.sort_by(f64::total_cmp);
        let frame_ms = self.times[PACED / 2];
        self.times.clear();
        let slow = frame_ms > SLOW_MS && !keep;
        let too_much = slow && self.detail <= 0.35;
        if slow {
            self.detail = (self.detail * 0.75).max(LEAST_DETAIL);
        }
        Some(Paced { frame_ms, detail: self.detail, too_much })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_weak_device_gets_less_and_an_iphone_the_middle() {
        assert_eq!(Quality::guess(Some(4.0), Some(8), true, false), Quality::Low);
        assert_eq!(Quality::guess(Some(8.0), Some(4), true, false), Quality::Low);
        assert_eq!(Quality::guess(None, None, false, false), Quality::Low);
        assert_eq!(Quality::guess(None, Some(4), true, true), Quality::Medium);
        assert_eq!(Quality::guess(Some(8.0), Some(8), true, false), Quality::Medium);
        assert_eq!(Quality::guess(Some(8.0), Some(8), false, false), Quality::High);
        for q in [Quality::Low, Quality::Medium, Quality::High] {
            assert_eq!(Quality::from_name(q.name()), Some(q));
        }
    }

    #[test]
    fn slow_frames_draw_less_and_then_say_its_too_much() {
        let run = |pace: &mut Pace, ms: f64, keep: bool| (0..PACED).filter_map(|_| pace.frame(ms, keep)).last().unwrap();
        let mut pace = Pace::default();
        assert_eq!(run(&mut pace, 16.0, false), Paced { frame_ms: 16.0, detail: 1.0, too_much: false });
        assert_eq!(run(&mut pace, 50.0, true).detail, 1.0);
        let details: Vec<Paced> = (0..5).map(|_| run(&mut pace, 50.0, false)).collect();
        assert_eq!(details[0].detail, 0.75);
        assert_eq!(details[3].detail, LEAST_DETAIL);
        assert!(!details[3].too_much && details[4].too_much);
    }
}
