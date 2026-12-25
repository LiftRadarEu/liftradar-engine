// A ski day's forest from the map: OpenFreeMap's tiles over the day's land, fetched for the Rust core
// (core/trailrider-core/src/forest_map.rs), which says which and draws the forests in them. Without
// it (offline, OpenFreeMap down, land nobody has mapped) the core makes a forest up.

import * as core from '../core/wasm/core.js';
import type { DayMeta } from './common.ts';

/** How much of the land is forest, a byte a point, for `scatterPines` and `dayLand`. */
export type ForestMap = Uint8Array;

/** The day plays without the map's forest rather than wait longer for it. */
const TIMEOUT_MS = 8_000;

async function load(meta: DayMeta, cx: number, cy: number, half: number): Promise<ForestMap | undefined> {
  const signal = AbortSignal.timeout(TIMEOUT_MS);
  const get = async (url: string) => {
    const answer = await fetch(url, { signal });
    if (!answer.ok) throw new Error(`${url}: ${answer.status}`);
    return answer;
  };
  const tilejson = await (await get(core.townTilejsonUrl())).text();
  const map = new core.ForestMap(Float64Array.from(meta.origin), meta.unit_m, cx, cy, half);
  try {
    const tiles = JSON.parse(map.tiles(tilejson)) as [z: number, x: number, y: number, url: string][];
    const read = await Promise.all(
      tiles.map(async ([z, x, y, url]) => map.provide(z, x, y, new Uint8Array(await (await get(url)).arrayBuffer()))),
    );
    return read.every(Boolean) ? map.build() : undefined;
  } finally {
    map.free();
  }
}

/** The last land's, kept: a day is drawn again for each style, and for its video. */
let last: { land: string; forest: Promise<ForestMap | undefined> } | undefined;

/** The forest over a square of a ski day's land, `half` each way from `cx, cy` in its samples' units; undefined without a map. */
export function loadForestMap(meta: DayMeta, cx: number, cy: number, half: number): Promise<ForestMap | undefined> {
  const land = JSON.stringify([meta.origin, meta.unit_m, cx, cy, half]);
  if (last?.land !== land) {
    const forest = load(meta, cx, cy, half).catch(() => {
      // Asked for again the next time.
      if (last?.land === land) last = undefined;
      return undefined;
    });
    last = { land, forest };
  }
  return last.forest;
}
