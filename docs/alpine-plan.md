# The alpine map (prototype)

A resort on its own land as it is: terrain from national surveys and its real forest, a cut-out piece that melts
into the sky at its edges, as the map before it. Drawn on the web (WebGPU), in the resort viewer with
`alpine: '<where the packs are>'`, on the iPhone (Metal) and on Android (OpenGL ES
3.0); a resort with no pack is drawn as before. What it is made of comes from the core
(`core/trailrider-core/src/alpine/`), which the phones have too ([below](#the-phones)).

- **Packs**: `tools/alpine/pack.py <country>/<id> --out web/public/alpine` (its header has the files and their
  format). Heights from Mapterhorn's PMTiles archives, read by parts as `pmtiles extract` does (they ask that of bulk
  downloads, not tile by tile), forest, bare ground and ice from ESA WorldCover 2021. Not in git. `--horizon` adds the mountains
  round it for 64 km (over 1 MB more, and slower to load); the viewer draws them when a pack has them.
- **Its place**: a pack keeps the box of the outline it was made for (`box`), and the core plans the land on that
  (`ResortPlace::land_box`), not on the tiles' outline of today: their weekly build changes outlines, and the mountains
  would slide under the pistes. `pack.py --all` makes the missing packs, and again those whose outline moved over 300 m.
- **Elongated resorts** (Zillertal Arena, Les Menuires, eleven in January 2027) are a rectangle, not the square: at least
  2.5 km of land beside the outline, where that leaves the square a quarter narrower or more (`cut_round` in the core's
  `alpine/pack.rs` and in `pack.py`, the same rule). The frame, the grids and the textures stay the square's; what's outside
  `cut_m` isn't shaded, planted or drawn. It works on the packs there are; new ones have `cutheights`/`cutcover` files too,
  smaller to download (half or two thirds), beside the whole squares, which engines up to 0.12 take. `pack.py --all` makes those again.
- **Loading**: `alpine/pack.rs` reads a pack (`web/src/animation/alpineLand.ts` fetches it for the web).
  `Quality::tier` in `alpine/mod.rs` says what each quality (`high`, `medium`, `low`) loads and draws. The device's is guessed (memory, cores, touch), and goes down when frames are slow: first less detail,
  then, on the next visit, the quality below.
- **Drawing**: `alpineLayer.ts` (the land in pieces by distance, the shadows, worked out only when the sun moves),
  the phones' `AlpineLayer.swift` and `AlpineLayer.kt`. The shaders are shared (`shared/shaders/alpine.wgsl`, `alpine_shadow.wgsl`, over
  `land.wgsl`, which they share with `terrain.wgsl`); only the mountains round it are the web's own
  (`alpineShaders.ts`). In the core: which pieces and plots a frame shows (`alpine/view.rs`), and the trees, planted plot
  by plot as the camera nears (`alpine/forest.rs`).
- **A ski day** (`alpine/day.rs`): the realistic map's replay is drawn the same way, with no pack: its land is the day's
  own grid of heights, its forest the map's (`forest_map.rs`: the `wood` of OpenFreeMap's `landcover` layer, at most 16
  tiles a day; the credit is OpenFreeMap, © OpenMapTiles, © OpenStreetMap contributors), kept off its cliffs, runs, lifts
  and pistes. With no signal, or where nobody mapped the land, `woods.rs` makes one up as forests grow. Its trees are larger than life, as its rider
  is, so there are fewer (some 50 thousand at `medium`), and all in view are planted before the first frame. The cartoon
  and fantasy maps' pines stand in the same forests. The web fetches the tiles itself (`forestMap.ts`); an app calls
  `Tiles.forest(loader)` before `scene`.
- **Huts and restaurants**: OpenFreeMap's `poi` layer, read by the core with the towns (`towns.rs`); `huts.rs` keeps
  those along the pistes, `mapLabels.ts` writes them (`labels.food`, off unless asked for). Up the mountain each gets
  a house. The marks themselves are the page's to draw (`web/src/dev/resort.ts`).
- **One pass a frame**: `framePass.ts` and `cull.ts`, for the resort viewer with or without a pack. On a Galaxy A16 in
  Chrome the lifts' models were 9 million vertices a frame in over 20 passes.
  Frames a second there, turning (before the change Hintertux had 6 on low, 4 on medium):

  | Resort | low | medium | high |
  | --- | --- | --- | --- |
  | Hintertux | 51 | 28 | 20 |
  | Špindlerův Mlýn | 48 | 25 | not measured |
  | Kitzbühel | 40 | 25 | not measured |
  An iPhone 16 Pro (iOS 27.3, WKWebView, files served on the phone) holds its 60 in all three resorts and qualities; it
  picks `medium`. Loading there says nothing of the download.
- **Look at it**: `cd web && npm run dev`, then `/dev/resort.html?r=at/hintertux`; `&quality=low`, `&alpine=0` (the
  map as it was), `&horizon=1` (the packs in `web/public/alpine-horizon`). `node tools/pace.mjs <country>/<id> <lon>,<lat>` measures frame times.

## The phones

Both draw it, a resort without a pack as before. **An app must not hand a pack to an engine before the release that has
this** (0.7.1 and older): the scene it gets is made for a renderer that draws it.

An iPhone 16 Pro (iOS 27.3) turning the map holds its 60 frames a second in Hintertux at `low`, `medium` and `high`, and
in Kitzbühel and Špindlerův Mlýn at `medium`, the one it picks, from afar and low over the forest; a frame takes its GPU
7 to 11 ms there. Dragging the sun's hour quickly, which draws the shadows again, takes Kitzbühel down to 47.
A frame is one pass, whose samples and depth never leave the GPU's tiles.

A Galaxy A16 (Android 16, 4 GB, a weak phone) picks `low`. Frames a second, the map turning:

| | with a pack, from afar | close | hour dragged | without a pack, from afar | close |
| --- | --- | --- | --- | --- | --- |
| Hintertux | 60 | 60 | 52 | 19 | 35 |
| Špindlerův Mlýn | 58 | 60 | 33 | 14 | 23 |
| Kitzbühel | 60 | 41 | 16 | 11 | 23 |

At `medium` it has 41 and 35 in Hintertux. The map with a pack is quicker as its land is drawn in pieces and at 1.5 pixels
a dp, not the screen's 2.8. At `high`, more than it can draw, it drew less and less and then said so (`onSlow`).

What `trailrider-ffi` gives (all of it before `ResortLoader.prepare`):

1. `terrain_meta_url()`: fetch it; a 404 is a resort without a pack, drawn as today with nothing else to do.
2. `terrain_files(meta, quality)`: the files of that quality (`name`, `url`, `bytes`). `quality` is
   `guess_alpine_quality(memory_gb, cores, apple)`, or what the app kept from last time. On Android the memory is
   `ActivityManager.MemoryInfo.totalMem` over 2³⁰.
3. `provide_terrain(name, data)` for each, gzipped or not; false is a broken file, to fetch again. With all of them the
   land is the pack's, on its own `box`, and `prepare` asks for no height tiles. With one missing the resort is drawn as today.
4. `terrain_credits()`: the pack's sources.

`Scene.alpine()` is then the land, forest and what of them a frame shows (`AlpineMap`), for the renderers.

`Tiles.terrain(loader, quality, kept)` does steps 1 to 3 on both, with the files kept in `Tiles.cacheDirectory` (iPhone)
or `Tiles.cacheDir` (Android).
A copy that's all there is used at once, whatever the network does; a newer pack is fetched meanwhile, by a loader of its
own (`afresh`), and used the next time. Its `meta.json` waits beside the old one as `meta.json.next`, written once all its
files are in, so a pack half fetched is never used, nor two mixed. With a copy at another quality only, this quality is
waited for 4 s, then the copy is used. A 404 takes the copy's `meta.json` away.

What an app changes when it takes the release:

- **The engine's version**, and the steps above where it fetches tiles.
- **Marks for huts and restaurants**: `LabelLayers.food` (off by default) puts them among a frame's labels, kind
  `food`. `OrbitPreview` doesn't draw them: its `onFood` hands them over on the main thread, each with its place on the
  picture, whenever they change. The app draws the marks and has their switch. A `when` or `switch` of its own over
  `LabelKind` needs the new case.
- **Credits**: "Terrain: Mapterhorn, ESA WorldCover" on the map, linking to https://liftradar.eu/sources#terrain.
- **Offline copies**: keep `meta.json` and that quality's files with the resort's tiles, under the names `kept` hears
  (`Tiles.cacheName`). A file's name has its content's hash, so one already kept never needs fetching again;
  `meta.json` does, and files it no longer names can go.
- **Quality**: `OrbitPreview` draws less of the map while its frames are slow. When even the least is too much, its
  `onSlow` gives the quality to load the next time, for the app to keep.

## Before it goes on the site

- Measure on an older iPhone and a middling Android phone.
- The forest painted far away is smooth. The apps' map without a pack still has the cartoon houses.
- Packs for every resort. The first three (Hintertux, Kitzbühel, Špindlerův Mlýn) are served from the Worker
  `liftradar-terrain`, which the site's repo deploys (its DEVELOPMENT.md, "Terrain packs").

## The data's terms (read 2026-12-23)

Packs may be made, changed, hosted by us and used commercially, for every country with resorts in LiftRadar. Credits
are the one condition nearly all share.

- **Mapterhorn** adds no license of its own to the tiles, and allows storing and hosting them
  (https://mapterhorn.com/faq). It aims for sources no stricter than CC BY; each one's license and producer are in
  https://download.mapterhorn.com/attribution.json. A credit to it is welcome, not required.
- **The surveys**: CC BY (Austria, Czechia, Slovakia, Slovenia, Spain, Norway, Finland, most of Italy, Bavaria), CC0
  (Sweden, South Tyrol), dl-de/by-2.0 (Baden-Württemberg, Saxony, Thuringia and others), Licence Ouverte 2.0 (France), swisstopo's
  terms, GUGiK's (Poland), OGL-ROU (Romania). All but the CC0 ones and dl-de/zero (Hesse, North Rhine-Westphalia, Berlin) want
  their source named. CC BY also wants it said that the data was changed.
- **Copernicus GLO-30** is under the whole map and all there is for Greece, Bulgaria, Serbia and Andorra, at 30 m. It
  wants these two sentences: "produced using Copernicus WorldDEM-30 © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH
  2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved" and "The organisations in charge of the
  Copernicus programme by law or by delegation do not incur any liability for any use of the Copernicus WorldDEM-30".
- **ESA WorldCover 2021**: CC BY 4.0, with the credit already in `pack.py`.
- **How to credit**: a short line on the map ("Terrain: Mapterhorn, ESA WorldCover") linking to a section of our own
  with every source used, its license, the two Copernicus sentences, and that we changed the data (resampled, packed).
