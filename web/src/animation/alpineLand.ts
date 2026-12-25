// A resort's land for the alpine map, from the pack tools/alpine/pack.py makes of it. The core reads the pack, plants
// its forest and says what a camera sees of it (core/trailrider-core/src/alpine); this fetches the files of the
// device's quality, so a weaker one downloads less as well as drawing less.

import * as core from '../core/wasm/core.js';
import type { ForestMap } from './forestMap.ts';

export type AlpineQuality = 'high' | 'medium' | 'low';

/** What a quality loads and draws (the core's alpine::Tier, which says more of each). */
export type AlpineTier = {
  /** Metres between the points of the land's own grid. */
  grid: number;
  /** Texels a side of the near light map, times the grid's points. */
  light: number;
  /** Trees stand this far from the camera; past it the forest is painted on the land. */
  treesM: number;
  /** The pistes' picture, pixels a side. */
  pistePx: number;
  /** Device pixels a CSS pixel, at most. */
  dpr: number;
};

const REMEMBERED = 'liftradar-3d-quality';

/** The quality for this device: what an earlier visit found it can draw, else a guess from what the browser says of it. */
export function guessQuality(): AlpineQuality {
  try {
    const kept = localStorage.getItem(REMEMBERED);
    if (kept === 'high' || kept === 'medium' || kept === 'low') return kept;
  } catch {
    // No storage (a private window): guess each time.
  }
  const { deviceMemory } = navigator as { deviceMemory?: number }; // Chrome only, 8 at most
  // Safari says 4 cores on every iPhone and gives no memory.
  return core.guessAlpineQuality(
    deviceMemory,
    navigator.hardwareConcurrency || undefined,
    matchMedia('(pointer: coarse)').matches,
    navigator.vendor.startsWith('Apple'),
  ) as AlpineQuality;
}

/** The next quality down, remembered for this device's next visit. */
export function stepDown(from: AlpineQuality) {
  const next = core.alpineQualityBelow(from);
  try {
    if (next) localStorage.setItem(REMEMBERED, next);
  } catch {
    // As above.
  }
}

export type AlpineLand = {
  quality: AlpineQuality;
  tier: AlpineTier;
  /** Half the near square's side, metres, and the margin round the outline that makes it so. */
  halfM: number;
  marginM: number;
  /** The outline's box its square goes round (west, south, east, north), as it was then; none in the first packs. */
  box?: [number, number, number, number];
  /** The near land at the tier's grid, `n` by `n`, row by row, north first. */
  n: number;
  heights: Float32Array;
  /** The mountains round it to the horizon; without them the square is a cut-out piece. */
  round: boolean;
  bytes: number;
  /** Every tree in view planted before a frame is drawn: a day's are few, and a video's frames mustn't grow them. */
  atOnce?: boolean;
  core: core.AlpineLand;
};

async function unzipped(url: string): Promise<Uint8Array> {
  const response = await fetch(url);
  if (!response.ok || !response.body) throw new Error(`${url}: ${response.status}`);
  const data = new Uint8Array(await response.arrayBuffer());
  // A server that says the file is gzip has it unpacked by the browser already.
  if (data[0] !== 0x1f || data[1] !== 0x8b) return data;
  const plain = new Blob([data]).stream().pipeThrough(new DecompressionStream('gzip'));
  return new Uint8Array(await new Response(plain).arrayBuffer());
}

/** The pack of `resort` under `base`, at `quality`; null when there is none. Free its `core` after. */
export async function loadAlpine(base: string, resort: string, quality: AlpineQuality): Promise<AlpineLand | null> {
  const folder = `${base.replace(/\/$/, '')}/${resort}`;
  const response = await fetch(`${folder}/meta.json`);
  // A dev server answers a missing file with its page.
  if (!response.ok || !response.headers.get('content-type')?.includes('json')) return null;
  const pack = core.AlpinePack.read(await response.text(), quality);
  if (!pack) return null;
  const [marginM, box, bytes] = [pack.marginM, pack.box, pack.bytes];
  try {
    const files = await Promise.all(pack.files().map((file) => unzipped(`${folder}/${file}`)));
    files.forEach((data, k) => {
      pack.provide(k, data);
    });
  } catch (error) {
    pack.free();
    throw error;
  }
  const land = pack.land();
  return {
    quality,
    tier: JSON.parse(core.alpineTier(quality)) as AlpineTier,
    halfM: land.halfM,
    marginM,
    ...(box ? { box: Array.from(box) as [number, number, number, number] } : {}),
    n: land.n,
    heights: land.heights(),
    round: land.farHalfM !== undefined,
    bytes,
    core: land,
  };
}

/**
 * A ski day's land (the core's alpine::day), from its own heights, for its scene's unit `pxM`: its forest the map's
 * (forestMap.ts), or made up without one, grown clear of
 * its runs (`points`), its lifts (`paths`) and its pistes' picture.
 */
export function dayLand(
  grid: { heights: Float32Array; n: number },
  halfM: number,
  pxM: number,
  quality: AlpineQuality,
  points: Float32Array,
  paths: readonly (readonly number[])[],
  pistes?: ImageData,
  forest?: ForestMap,
): AlpineLand {
  const land = core.AlpineLand.ofDay(grid.heights, grid.n, halfM, pxM, quality, forest);
  land.growDayForest(points, Float64Array.from(paths.flat()), pxM, pistes?.width ?? 0, pistes && paintedBits(pistes));
  return {
    quality,
    tier: JSON.parse(land.tier()) as AlpineTier,
    halfM,
    marginM: 0,
    n: grid.n,
    heights: grid.heights,
    round: false,
    bytes: 0,
    atOnce: true,
    core: land,
  };
}

/** What's painted on the snow, a bit a pixel, for the core to keep the trees off it. */
export function paintedBits({ data, width, height }: Pick<ImageData, 'data' | 'width' | 'height'>): Uint8Array {
  const bits = new Uint8Array(Math.ceil((width * height) / 8));
  const pixels = new Uint32Array(data.buffer, data.byteOffset, width * height);
  for (let i = 0; i < pixels.length; i++) {
    if (pixels[i] === 0xffffffff) continue; // bare snow, most of it
    if (Math.min(data[i * 4]!, data[i * 4 + 1]!, data[i * 4 + 2]!) < 245) bits[i >> 3]! |= 1 << (i & 7);
  }
  return bits;
}
