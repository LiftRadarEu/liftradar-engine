# The alpine map (prototype)

A resort on its own land as it is: terrain from national surveys and its real forest, a cut-out piece that melts
into the sky at its edges, as the map before it. Web only so far (WebGPU), in the resort viewer with `alpine: '<where the packs are>'`; a resort with
no pack is drawn as before.

- **Packs**: `tools/alpine/pack.py <country>/<id> --out web/public/alpine` (its header has the files and their
  format). Heights from Mapterhorn's PMTiles archives, read by parts as `pmtiles extract` does (they ask that of bulk
  downloads, not tile by tile), forest, bare ground and ice from ESA WorldCover 2021. Not in git. `--horizon` adds the mountains
  round it for 64 km (over 1 MB more, and slower to load); the viewer draws them when a pack has them.
- **Its place**: a pack keeps the box of the outline it was made for (`box`), and the core plans the land on that
  (`ResortPlace::land_box`), not on the tiles' outline of today: their weekly build changes outlines, and the mountains
  would slide under the pistes. `pack.py --all` makes the missing packs, and again those whose outline moved over 300 m.
- **Loading**: `web/src/animation/alpineLand.ts`. `TIERS` says what each quality (`high`, `medium`, `low`) loads and
  draws. The device's is guessed (memory, cores, touch), and goes down when frames are slow: first less detail,
  then, on the next visit, the quality below.
- **Drawing**: `alpineLayer.ts` (the land in pieces by distance, the shadows, worked out only when the sun moves),
  `alpineTrees.ts` (trees planted plot by plot as the camera nears), `alpineShaders.ts`.
- **Huts and restaurants**: OpenFreeMap's `poi` layer, read by the core with the towns (`towns.rs`); `huts.ts` keeps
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

## Before it goes on the site

- Measure on an older iPhone and one more Android phone.
- The shaders are the web's own: the phones need them in `shared/shaders` and in their renderers.
- The forest painted far away is smooth. The apps' realistic map still has the cartoon houses.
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
