//! A liftradar resort on its own, with no day (liftradar's docs/3d-engine-plan.md, step 1): where it
//! is (its outline in the ski tiles' resorts.geojson), which tiles it's in, its land, and its lifts
//! and pistes there, for the engine to draw as it draws a day's.

use super::SkiData;
use super::data::ZOOM;
use super::geo::{Frame, bounds, inside_area};
use super::lift_match::lifts_and_info_of_resort;
use super::pistes::pistes_of_resort;
use super::types::{LiftInfo, Piste, PisteInfo, Point2, ResortLift, TwinLift};
use crate::DayMeta;
use crate::earth::to_mercator;
use crate::plan::{ResortLand, plan_resort};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A resort as resorts.geojson has it: its liftradar id (<country>/<id>), name, and every
/// [lon, lat] of its outline's rings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResortPlace {
    pub id: String,
    pub name: String,
    pub outline: Vec<Point2>,
    /// The other resorts drawn with it as one, by their liftradar ids: a linked ski area's (find_area).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<String>,
    /// The box (west, south, east, north) its land goes round, instead of the outline's own: a terrain pack's, made
    /// for the outline of its day, which the tiles' weekly build may have changed since.
    #[serde(rename = "box", default, skip_serializing_if = "Option::is_none")]
    pub land_box: Option<[f64; 4]>,
}

impl ResortPlace {
    /// Whether `lr` is this resort, or one of those drawn with it.
    fn has(&self, lr: Option<&str>) -> bool {
        lr.is_some_and(|lr| self.id == lr || self.also.iter().any(|id| id == lr))
    }
}

/// The resorts `lrs` (<country>/<id>) in resorts.geojson's text as one place, a linked ski area called `name`: every
/// outline of theirs, and their lifts and pistes when it's drawn. Those without an outline are left out; None when
/// none has one. An error when the text isn't JSON.
pub fn find_area(resorts: &str, lrs: &[String], name: &str) -> Result<Option<ResortPlace>, serde_json::Error> {
    let mut area: Option<ResortPlace> = None;
    let all: Value = serde_json::from_str(resorts)?;
    for lr in lrs {
        let Some(place) = place_of(&all, lr) else { continue };
        match &mut area {
            None => area = Some(ResortPlace { name: name.to_owned(), ..place }),
            Some(area) if !area.has(Some(lr)) => {
                area.outline.extend(place.outline);
                area.also.push(place.id);
            }
            Some(_) => {}
        }
    }
    Ok(area)
}

/// The resort `lr` in resorts.geojson's text, if it's there with an outline; its name is its
/// `name`, else its first ski area's, else its id. An error when the text isn't JSON.
pub fn find_resort(resorts: &str, lr: &str) -> Result<Option<ResortPlace>, serde_json::Error> {
    Ok(place_of(&serde_json::from_str(resorts)?, lr))
}

fn place_of(resorts: &Value, lr: &str) -> Option<ResortPlace> {
    let feature = resorts["features"].as_array()?.iter().find(|f| f["properties"]["id"].as_str() == Some(lr))?;
    let geometry = &feature["geometry"];
    let polygons: Vec<&Value> = match geometry["type"].as_str() {
        Some("MultiPolygon") => geometry["coordinates"].as_array().map(|ps| ps.iter().collect()).unwrap_or_default(),
        Some("Polygon") => vec![&geometry["coordinates"]],
        _ => Vec::new(),
    };
    let outline: Vec<Point2> = polygons
        .iter()
        .filter_map(|p| p.as_array())
        .flatten()
        .filter_map(|ring| ring.as_array())
        .flatten()
        .filter_map(|p| Some([p.get(0)?.as_f64()?, p.get(1)?.as_f64()?]))
        .collect();
    if outline.is_empty() {
        return None;
    }
    let properties = &feature["properties"];
    let name = properties["name"].as_str().or_else(|| properties["areas"][0].as_str()).unwrap_or(lr).to_owned();
    Some(ResortPlace { id: lr.to_owned(), name, outline, also: Vec::new(), land_box: None })
}

/// The zoom-10 ski tiles under an outline's box, column by column.
pub fn outline_tiles(outline: &[Point2]) -> Vec<[u32; 2]> {
    if outline.is_empty() {
        return Vec::new();
    }
    let n = f64::from(1u32 << ZOOM);
    let tile = |lon: f64, lat: f64| {
        let [mx, my] = to_mercator(lon, lat);
        let at = |m: f64| (m * n).floor().clamp(0.0, n - 1.0) as u32;
        [at(mx), at(my)]
    };
    let lon = |f: fn(f64, f64) -> f64| outline.iter().map(|p| p[0]).fold(outline[0][0], f);
    let lat = |f: fn(f64, f64) -> f64| outline.iter().map(|p| p[1]).fold(outline[0][1], f);
    let [x0, y0] = tile(lon(f64::min), lat(f64::max));
    let [x1, y1] = tile(lon(f64::max), lat(f64::min));
    (x0..=x1).flat_map(|x| (y0..=y1).map(move |y| [x, y])).collect()
}

/// A resort to draw: its land, its outline on it (local units), and its lifts and pistes, with what
/// the map says of each (`lift_info`, `piste_info`, in the same order) for when one is picked.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResortView {
    pub name: String,
    pub land: ResortLand,
    pub outline: Vec<Point2>,
    pub lifts: Vec<ResortLift>,
    pub pistes: Vec<Piste>,
    pub lift_info: Vec<LiftInfo>,
    pub piste_info: Vec<PisteInfo>,
    /// The lifts drawn as one of `lifts`, their twin, for a phone asking for one by its line.
    #[serde(skip)]
    pub twins: Vec<TwinLift>,
}

/// A liftradar resort's details file (`json/<country>/<id>.details.json`), as far as the lifts' and slopes' statuses go.
#[derive(Deserialize)]
struct Details {
    country: String,
    id: String,
    #[serde(default)]
    lifts: Option<Vec<DetailsItem>>,
    #[serde(default)]
    slopes: Option<Vec<DetailsItem>>,
}

/// A lift's or slope's status in a details file, as far as it's known.
#[derive(Clone, Copy, PartialEq)]
enum Said {
    Open,
    Preparation,
    Closed,
}

#[derive(Deserialize)]
struct DetailsItem {
    /// One without says nothing, and the rest of the file still counts.
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    status: Option<String>,
}

impl ResortView {
    /// Each lift's status from liftradar's details files (the resort's, and those of its linked area's
    /// members, whose lifts it may show too), by the item the tiles link it to: open runs, closed doesn't,
    /// and preparation counts as open (the way to a lift takes it) but is marked so (ResortLift::preparation)
    /// where no item of the lift is open. A status it doesn't know, a lift no file lists and a file it can't
    /// read say nothing. A piste goes by its slope's: open is, closed and in preparation aren't. Called again, it starts anew from the files given. As `set_status` with no resort closed.
    pub fn set_details(&mut self, files: &[String]) {
        self.set_status(files, &[]);
    }

    /// As `set_details`, and every lift of the resorts `closed` (`<country>/<id>`: those liftradar says are
    /// closed) is closed too, whatever their files say: a lift is closed when every resort it belongs to
    /// is. So is every piste of theirs. A lift of no resort the tiles name goes by its files alone.
    pub fn set_status(&mut self, files: &[String], closed: &[String]) {
        let mut state = std::collections::HashMap::new();
        for file in files {
            let Ok(details) = serde_json::from_str::<Details>(file) else { continue };
            for lift in details.lifts.into_iter().chain(details.slopes).flatten() {
                let Some(id) = lift.id else { continue };
                let said = match lift.status.as_deref() {
                    Some("open") => Said::Open,
                    Some("preparation") => Said::Preparation,
                    Some("closed") => Said::Closed,
                    _ => continue,
                };
                state.insert(format!("{}/{}/{}", details.country, details.id, id), said);
            }
        }
        for lift in &mut self.lifts {
            lift.preparation = false;
            if !lift.resorts.is_empty() && lift.resorts.iter().all(|r| closed.contains(r)) {
                lift.open = Some(false);
                continue;
            }
            let said: Vec<Said> = lift.items.iter().filter_map(|item| state.get(item).copied()).collect();
            lift.open = if said.contains(&Said::Open) {
                Some(true)
            } else if said.contains(&Said::Preparation) {
                lift.preparation = true;
                Some(true)
            } else if !said.is_empty() && said.len() == lift.items.len() {
                Some(false)
            } else {
                None
            };
        }
        for piste in &mut self.pistes {
            let resort_closed = piste.resort.as_ref().is_some_and(|r| closed.contains(r));
            let said = piste.item.as_ref().and_then(|item| state.get(item)).copied();
            piste.open = if resort_closed { Some(false) } else { said.map(|said| said == Said::Open) };
            piste.shut = !resort_closed && said == Some(Said::Closed);
        }
    }

    /// As a day's meta, with no samples, for the engine: on `date` (YYYY-MM-DD, for the sun) with the
    /// local clock `utc_offset_s` from UTC, its lifts as the resort's lifts nobody rode.
    pub fn meta(&self, date: &str, utc_offset_s: i32) -> DayMeta {
        DayMeta {
            date: date.to_owned(),
            utc_offset_s,
            origin: self.land.origin,
            unit_m: self.land.unit_m,
            sample_s: 3,
            samples: 0,
            activities: Vec::new(),
            kind: None,
            one_run: false,
            lifts: None,
            resort_lifts: (!self.lifts.is_empty()).then(|| self.lifts.clone()),
            pistes: (!self.pistes.is_empty()).then(|| self.pistes.clone()),
        }
    }
}

/// The resort at `place` on the tiles' data, `margin_m` of land around its outline: its lifts as a
/// day's resort has them (lifts_of_resort) and its pistes. None for an outline with no points.
pub fn resort_view(data: &SkiData, place: &ResortPlace, margin_m: f64) -> Option<ResortView> {
    let land = match place.land_box {
        Some([west, south, east, north]) if !place.outline.is_empty() => plan_resort(&[[west, south], [east, north]], margin_m)?,
        _ => plan_resort(&place.outline, margin_m)?,
    };
    let frame = Frame::at(land.origin, land.unit_m, land.lat);
    let (lifts, twins) = lifts_and_info_of_resort(data, |lr| place.has(lr), &frame);
    let (lifts, lift_info) = lifts.into_iter().unzip();
    let (pistes, piste_info) = pistes_of_resort(&frame, &data.runs, |lr| place.has(lr)).into_iter().unzip();
    Some(ResortView {
        name: place.name.clone(),
        land,
        outline: place.outline.iter().map(|&[lon, lat]| frame.local(lon, lat)).collect(),
        lifts,
        pistes,
        lift_info,
        piste_info,
        twins,
    })
}

/// Which of a resort's pistes no way to a lift may ski: those shut (Piste::shut), and the lines nothing
/// says of that lie mostly in a closed one's area, as most lines in an area have no status of their own.
pub fn closed_pistes(pistes: &[Piste]) -> Vec<bool> {
    let areas = |of: &dyn Fn(&Piste) -> bool| -> Vec<(&Vec<Vec<Point2>>, [f64; 4])> {
        pistes
            .iter()
            .filter(|p| of(p))
            .filter_map(|p| p.areas.as_ref())
            .map(|rings| (rings, bounds(rings.iter().flatten().copied())))
            .collect()
    };
    let (closed, running) = (areas(&|p| p.shut), areas(&|p| p.open.is_some() && !p.shut));
    let within = |[x, y]: Point2, areas: &[(&Vec<Vec<Point2>>, [f64; 4])]| {
        areas.iter().any(|(rings, [x0, y0, x1, y1])| x >= *x0 && x <= *x1 && y >= *y0 && y <= *y1 && inside_area([x, y], rings))
    };
    let mostly_in_closed = |line: &[Point2]| {
        const PIECES: u32 = 8; // looked at in the middle of each, of every stretch between two points
        let (mut length, mut in_closed) = (0.0, 0.0);
        for w in line.windows(2) {
            let piece = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]) / f64::from(PIECES);
            for k in 0..PIECES {
                let t = (f64::from(k) + 0.5) / f64::from(PIECES);
                let p = [w[0][0] + (w[1][0] - w[0][0]) * t, w[0][1] + (w[1][1] - w[0][1]) * t];
                length += piece;
                if within(p, &closed) && !within(p, &running) {
                    in_closed += piece;
                }
            }
        }
        in_closed > length / 2.0
    };
    pistes.iter().map(|p| p.shut || (p.open.is_none() && !closed.is_empty() && p.line.as_deref().is_some_and(mostly_in_closed))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ski::types::{LiftFacts, LiftKind};

    fn lift(items: &[&str]) -> ResortLift {
        ResortLift {
            kind: LiftKind::Gondola,
            id: "1".into(),
            line: [[0.0, 0.0], [1.0, 1.0]],
            under: Vec::new(),
            path: Vec::new(),
            facts: LiftFacts::default(),
            items: items.iter().map(|&i| i.to_owned()).collect(),
            resorts: Vec::new(),
            whole: Vec::new(),
            open: None,
            preparation: false,
        }
    }

    fn view(lifts: Vec<ResortLift>) -> ResortView {
        let land = ResortLand { origin: [0.0; 2], unit_m: 1.0, centre: [0.0; 2], half_m: 1.0, ground_scale: 1.0, lat: 47.0, lng: 11.0 };
        ResortView {
            name: "Hintertux".into(),
            land,
            outline: Vec::new(),
            lifts,
            pistes: Vec::new(),
            lift_info: Vec::new(),
            piste_info: Vec::new(),
            twins: Vec::new(),
        }
    }

    #[test]
    fn an_area_is_its_resorts_outlines_lifts_and_pistes_as_one() {
        let square = |id: &str, w: f64| {
            format!(
                r#"{{"properties": {{"id": "{id}", "name": "{id}"}}, "geometry": {{"type": "Polygon",
                "coordinates": [[[{w}, 45.3], [{e}, 45.3], [{e}, 45.31], [{w}, 45.3]]]}}}}"#,
                e = w + 0.01
            )
        };
        let resorts = format!(r#"{{"features": [{}, {}, {}]}}"#, square("fr/a", 6.5), square("fr/b", 6.6), square("fr/c", 6.7));
        let ids = |ids: &[&str]| ids.iter().map(|&i| i.to_owned()).collect::<Vec<_>>();
        let area = find_area(&resorts, &ids(&["fr/a", "fr/none", "fr/b", "fr/a"]), "A and B").unwrap().unwrap();
        assert_eq!((area.name.as_str(), area.id.as_str(), area.also.as_slice()), ("A and B", "fr/a", ids(&["fr/b"]).as_slice()));
        assert_eq!(area.outline.len(), 8);
        assert_eq!(find_area(&resorts, &ids(&["fr/none"]), "None").unwrap(), None);

        let lift = |lr: &str, w: f64| {
            format!(r#"{{"type": "gondola", "lr": "{lr}", "areas": [], "c": [[{w}, 45.3, 1000], [{w}, 45.309, 1500]]}}"#)
        };
        let run = |lr: &str, w: f64| {
            format!(r#"{{"uses": ["downhill"], "difficulty": "easy", "lr": "{lr}", "areas": [], "c": [[{w}, 45.309], [{w}, 45.3]]}}"#)
        };
        let tile = format!(
            r#"{{"v": 1, "areas": [], "lifts": [{}, {}, {}], "runs": [{}, {}, {}]}}"#,
            lift("fr/a", 6.501),
            lift("fr/b", 6.601),
            lift("fr/c", 6.701),
            run("fr/a", 6.502),
            run("fr/b", 6.602),
            run("fr/c", 6.702)
        );
        let data = SkiData::merge("", &[Some(tile.as_str())]).unwrap();
        let view = resort_view(&data, &area, 500.0).unwrap();
        assert_eq!((view.name.as_str(), view.lifts.len(), view.pistes.len()), ("A and B", 2, 2));
        let one = resort_view(&data, &find_resort(&resorts, "fr/a").unwrap().unwrap(), 500.0).unwrap();
        assert_eq!((one.lifts.len(), one.pistes.len()), (1, 1));
        assert!(view.land.half_m > 4.0 * one.land.half_m - 2000.0);
    }

    #[test]
    fn a_lift_runs_when_any_of_its_items_does_or_is_in_preparation_and_is_closed_only_when_all_are() {
        let details = r#"{"country": "at", "id": "hintertux", "lifts": [
            {"id": "L_1", "name": "Gletscherbus 1", "status": "open"},
            {"id": "L_2", "name": "8er Sommerberg", "status": "closed"},
            {"id": "L_3", "name": "Schlegeis", "status": "preparation"},
            {"id": "L_4", "name": "Babylift", "status": "something new"}
        ]}"#;
        let mut v = view(vec![
            lift(&["at/hintertux/L_2", "at/hintertux/L_1"]),
            lift(&["at/hintertux/L_2", "at/hintertux/L_3"]),
            lift(&["at/hintertux/L_2", "at/hintertux/L_9"]),
            lift(&["at/hintertux/L_4"]),
            lift(&[]),
        ]);
        v.set_details(&["not json".into(), details.into()]);
        let open: Vec<Option<bool>> = v.lifts.iter().map(|l| l.open).collect();
        assert_eq!(open, [Some(true), Some(true), None, None, None]);
        // Open as in preparation only where none of its items is open.
        let preparation: Vec<bool> = v.lifts.iter().map(|l| l.preparation).collect();
        assert_eq!(preparation, [false, true, false, false, false]);
        // Again without files: nothing is known any more.
        v.set_details(&[]);
        assert!(v.lifts.iter().all(|l| l.open.is_none() && !l.preparation));
    }

    #[test]
    fn every_lift_of_a_closed_resort_is_closed_whatever_its_file_says() {
        let details = r#"{"country": "it", "id": "kronplatz", "lifts": [{"id": "L_1", "status": "open"}]}"#;
        let of = |items: &[&str], resorts: &[&str]| ResortLift { resorts: resorts.iter().map(|&r| r.to_owned()).collect(), ..lift(items) };
        let mut v = view(vec![
            of(&["it/kronplatz/L_1"], &["it/kronplatz"]),
            of(&[], &["it/kronplatz"]),
            // Shared with a resort that isn't closed: its file says.
            of(&["it/kronplatz/L_1"], &["it/kronplatz", "it/gitschberg"]),
            of(&[], &[]),
        ]);
        v.set_status(&[details.into()], &["it/kronplatz".into()]);
        let open: Vec<Option<bool>> = v.lifts.iter().map(|l| l.open).collect();
        assert_eq!(open, [Some(false), Some(false), Some(true), None]);
        // None closed: as set_details.
        v.set_status(&[details.into()], &[]);
        let open: Vec<Option<bool>> = v.lifts.iter().map(|l| l.open).collect();
        assert_eq!(open, [Some(true), None, Some(true), None]);
    }

    #[test]
    fn a_piste_goes_by_its_slope_and_a_park_is_drawn_though_it_has_no_difficulty() {
        let square = r#"{"features": [{"properties": {"id": "at/a", "name": "A"}, "geometry": {"type": "Polygon",
            "coordinates": [[[11.0, 47.0], [11.02, 47.0], [11.02, 47.02], [11.0, 47.0]]]}}]}"#;
        let run = |uses: &str, more: &str| format!(r#"{{"uses": {uses}, "lr": "at/a", "c": [[11.0, 47.02], [11.0, 47.0]]{more}}}"#);
        let runs = [
            run(r#"["downhill"]"#, r#", "difficulty": "easy", "item": "at/a/S1""#),
            run(r#"["downhill"]"#, r#", "difficulty": "easy", "item": "at/a/S2""#),
            run(r#"["downhill"]"#, r#", "difficulty": "easy", "item": "at/a/S3""#),
            run(r#"["downhill"]"#, r#", "difficulty": "easy""#),
            run(r#"["snow_park"]"#, r#", "name": "Betterpark""#),
            run(r#"["downhill", "snow_park"]"#, r#", "difficulty": "intermediate""#),
            run(r#"["nordic"]"#, ""),
        ];
        let tile = format!(r#"{{"v": 1, "areas": [], "lifts": [], "runs": [{}]}}"#, runs.join(", "));
        let data = SkiData::merge("", &[Some(tile.as_str())]).unwrap();
        let mut v = resort_view(&data, &find_resort(square, "at/a").unwrap().unwrap(), 500.0).unwrap();
        use crate::ski::PisteColour::{Blue, Park, Red};
        assert_eq!(v.pistes.iter().map(|p| p.colour).collect::<Vec<_>>(), [Blue, Blue, Blue, Blue, Park, Red]);
        // A file with no list of lifts (null) still says of its slopes.
        let details = r#"{"country": "at", "id": "a", "lifts": null, "slopes": [
            {"id": "S1", "status": "open"}, {"id": "S2", "status": "closed"}, {"id": "S3", "status": "preparation"},
            {"id": null, "status": "open"}]}"#;
        v.set_details(&[details.into()]);
        let open = |v: &ResortView| v.pistes.iter().map(|p| p.open).collect::<Vec<_>>();
        assert_eq!(open(&v), [Some(true), Some(false), Some(false), None, None, None]);
        assert_eq!(closed_pistes(&v.pistes), [false, true, false, false, false, false]);
        v.set_status(&[details.into()], &["at/a".into()]);
        assert_eq!(open(&v), [Some(false); 6]);
        assert_eq!(closed_pistes(&v.pistes), [false; 6], "a closed resort's are still the way down");
        v.set_details(&[]);
        assert_eq!(open(&v), [None; 6]);
    }

    #[test]
    fn a_line_with_no_status_is_closed_with_the_area_it_is_in() {
        let line = |points: &[Point2], open| Piste {
            colour: crate::ski::PisteColour::Blue,
            line: Some(points.to_vec()),
            areas: None,
            also: None,
            tunnel: None,
            open,
            shut: false,
            item: None,
            resort: None,
        };
        let area = |x: f64, open| Piste {
            line: None,
            areas: Some(vec![vec![[x, 0.0], [x + 100.0, 0.0], [x + 100.0, 1000.0], [x, 1000.0], [x, 0.0]]]),
            ..line(&[], open)
        };
        let pistes = [
            Piste { shut: true, ..area(0.0, Some(false)) },
            area(200.0, Some(true)),
            area(400.0, Some(false)), // in preparation
            line(&[[50.0, 0.0], [50.0, 900.0]], None),
            line(&[[250.0, 0.0], [250.0, 900.0]], None),
            line(&[[450.0, 0.0], [450.0, 900.0]], None),
            // Only across it, and in it but said to be open.
            line(&[[-500.0, 500.0], [180.0, 500.0]], None),
            line(&[[60.0, 0.0], [60.0, 900.0]], Some(true)),
        ];
        assert_eq!(closed_pistes(&pistes), [true, false, false, true, false, false, false, false]);
        // In a hole in the closed area, it isn't in it.
        let mut holed = Piste { shut: true, ..area(0.0, Some(false)) };
        holed.areas.as_mut().unwrap().push(vec![[40.0, 10.0], [60.0, 10.0], [60.0, 990.0], [40.0, 990.0], [40.0, 10.0]]);
        assert_eq!(closed_pistes(&[holed, line(&[[50.0, 0.0], [50.0, 900.0]], None)]), [true, false]);
    }
}
