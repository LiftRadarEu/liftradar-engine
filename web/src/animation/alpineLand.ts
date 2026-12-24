// A resort's land for the alpine map, from the pack tools/alpine/pack.py makes of it: its heights, what
// covers them, and in some packs the mountains round it to the horizon. A device takes the files of its quality, so a
// weaker one downloads less as well as drawing less.

export type AlpineQuality = 'high' | 'medium' | 'low';

/** What each quality loads (metres between points) and draws. */
export type AlpineTier = {
  /** The heights file; finer than `grid`, it only sharpens the light. */
  heights: 5 | 10 | 20;
  /** The land's own grid, which the core stands everything on. */
  grid: 10 | 20;
  cover: 10 | 20;
  far: 60 | 120;
  /** Texels a side of the near light map, times the grid's points. */
  light: number;
  /** The land drawn at every point nearer than this, at every second one twice as far, and so on. */
  lodM: number;
  /** Trees stand this far from the camera; past it the forest is painted on the land. */
  treesM: number;
  /** Closer than this they are the finer model. */
  fineTreesM: number;
  /** Metres between trees, about. */
  treeStepM: number;
  /** The pistes' picture, pixels a side. */
  pistePx: number;
  /** Device pixels a CSS pixel, at most. */
  dpr: number;
};

export const TIERS: Record<AlpineQuality, AlpineTier> = {
  high: {
    heights: 5,
    grid: 10,
    cover: 10,
    far: 60,
    light: 2,
    lodM: 1800,
    treesM: 4500,
    fineTreesM: 700,
    treeStepM: 6.5,
    pistePx: 4096,
    dpr: 2,
  },
  medium: {
    heights: 10,
    grid: 10,
    cover: 10,
    far: 120,
    light: 1,
    lodM: 1000,
    treesM: 3200,
    fineTreesM: 300,
    treeStepM: 8,
    pistePx: 4096,
    dpr: 2,
  },
  low: {
    heights: 20,
    grid: 20,
    cover: 20,
    far: 120,
    light: 1,
    lodM: 1000,
    treesM: 2200,
    fineTreesM: 0,
    treeStepM: 11,
    pistePx: 2048,
    dpr: 1.5,
  },
};

const ORDER: AlpineQuality[] = ['low', 'medium', 'high'];
const REMEMBERED = 'liftradar-3d-quality';

/** The quality for this device: what an earlier visit found it can draw, else a guess from what the browser says of it. */
export function guessQuality(): AlpineQuality {
  try {
    const kept = localStorage.getItem(REMEMBERED) as AlpineQuality | null;
    if (kept && ORDER.includes(kept)) return kept;
  } catch {
    // No storage (a private window): guess each time.
  }
  const { deviceMemory } = navigator as { deviceMemory?: number }; // Chrome only, 8 at most
  const cores = navigator.hardwareConcurrency || 4;
  const phone = matchMedia('(pointer: coarse)').matches;
  // Safari says 4 cores on every iPhone and gives no memory: they're all quick enough for 'medium'.
  const apple = navigator.vendor.startsWith('Apple');
  if ((deviceMemory ?? 8) <= 4 || (cores <= 4 && !apple)) return 'low';
  return phone ? 'medium' : 'high';
}

/** The next quality down, remembered for this device's next visit; null when it's the lowest already. */
export function stepDown(from: AlpineQuality): AlpineQuality | null {
  const next = ORDER[ORDER.indexOf(from) - 1] ?? null;
  try {
    if (next) localStorage.setItem(REMEMBERED, next);
  } catch {
    // As above.
  }
  return next;
}

type PackFile = { file: string; n: number; bytes: number };
type HeightFile = PackFile & { min: number };
type PackMeta = {
  v: number;
  halfM: number;
  marginM: number;
  /** The outline's box its square goes round (west, south, east, north), as it was then; none in the first packs. */
  box?: [number, number, number, number];
  farHalfM?: number;
  heights: Record<string, HeightFile>;
  cover: Record<string, PackFile>;
  far?: Record<string, HeightFile>;
  farCover?: Record<string, PackFile>;
  credits: { text: string; url: string }[];
};

/** Heights `n` by `n`, row by row, north first. */
export type Square = { n: number; heights: Float32Array };
/** RGBA8, `n` by `n`: r forest, g bare ground, b ice, a water. */
export type Cover = { n: number; rgba: Uint8Array };

export type AlpineLand = {
  quality: AlpineQuality;
  tier: AlpineTier;
  /** Half the near square's side, metres, and the margin round the outline that makes it so. */
  halfM: number;
  marginM: number;
  box?: PackMeta['box'];
  /** The near land at the tier's grid. */
  near: Square;
  /** The heights as loaded, for the light. */
  fine: Square;
  cover: Cover;
  /** The mountains round it to the horizon; without them the square is a cut-out piece. */
  round: { farHalfM: number; far: Square; farCover: Cover } | null;
  credits: { text: string; url: string }[];
  bytes: number;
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

/** pack.py's write_heights, undone. */
export function decodeHeights(data: Uint8Array, n: number, min: number): Float32Array {
  const count = n * n;
  if (data.length !== count * 2) throw new Error(`heights: ${data.length} bytes for ${n} a side`);
  const q = new Uint16Array(count);
  for (let i = 0; i < count; i++) {
    const row = i >= n;
    const col = i % n > 0;
    const guess = row && col ? q[i - 1]! + q[i - n]! - q[i - n - 1]! : col ? q[i - 1]! : row ? q[i - n]! : 0;
    q[i] = guess + (data[i]! | (data[count + i]! << 8));
  }
  return Float32Array.from(q, (v) => min + v / 10);
}

function decodeCover(data: Uint8Array, n: number): Cover {
  const count = n * n;
  if (data.length !== count * 4) throw new Error(`cover: ${data.length} bytes for ${n} a side`);
  const rgba = new Uint8Array(count * 4);
  for (let k = 0; k < 4; k++) for (let i = 0; i < count; i++) rgba[i * 4 + k] = data[k * count + i]!;
  return { n, rgba };
}

/** Bilinear height of a square `half` metres each way at x, z. */
export function squareAt({ n, heights }: Square, half: number, x: number, z: number) {
  const at = (v: number) => Math.min(n - 1.001, Math.max(0, ((v + half) / (2 * half)) * (n - 1)));
  const [fx, fz] = [at(x), at(z)];
  const [c, r] = [Math.floor(fx), Math.floor(fz)];
  const [tx, tz] = [fx - c, fz - r];
  const h = (rr: number, cc: number) => heights[rr * n + cc]!;
  return (h(r, c) * (1 - tx) + h(r, c + 1) * tx) * (1 - tz) + (h(r + 1, c) * (1 - tx) + h(r + 1, c + 1) * tx) * tz;
}

const JOIN_M = 400; // the near land runs into the far over its outer strip, so there's no step where they meet

function join(near: Square, half: number, far: Square, farHalf: number) {
  const { n, heights } = near;
  const step = (2 * half) / (n - 1);
  const strip = Math.ceil(JOIN_M / step);
  for (let r = 0; r < n; r++) {
    for (let c = 0; c < n; c++) {
      const inside = Math.min(r, c, n - 1 - r, n - 1 - c);
      if (inside >= strip) {
        c = Math.max(c, n - 1 - strip); // on to the row's other end
        continue;
      }
      const t = inside / strip;
      const i = r * n + c;
      const out = squareAt(far, farHalf, c * step - half, r * step - half);
      heights[i] = out + (heights[i]! - out) * t * t * (3 - 2 * t);
    }
  }
}

/** The pack of `resort` under `base`, at `quality`; null when there is none. */
export async function loadAlpine(base: string, resort: string, quality: AlpineQuality): Promise<AlpineLand | null> {
  const folder = `${base.replace(/\/$/, '')}/${resort}`;
  const response = await fetch(`${folder}/meta.json`);
  // A dev server answers a missing file with its page.
  if (!response.ok || !response.headers.get('content-type')?.includes('json')) return null;
  const meta = (await response.json()) as PackMeta;
  if (meta.v !== 1) return null;
  const tier = TIERS[quality];
  // A wide resort has no file as fine as 5 m.
  const finest = meta.heights[tier.heights] ? tier.heights : tier.grid;
  const files = { heights: meta.heights[finest]!, cover: meta.cover[tier.cover]! };
  const farFiles = meta.farHalfM && meta.far && meta.farCover && { far: meta.far[tier.far]!, farCover: meta.farCover[tier.far]! };
  const wanted = [files.heights, files.cover, ...(farFiles ? [farFiles.far, farFiles.farCover] : [])];
  const [h, c, f, fc] = await Promise.all(wanted.map((x) => unzipped(`${folder}/${x.file}`)));
  const fine: Square = { n: files.heights.n, heights: decodeHeights(h!, files.heights.n, files.heights.min) };
  const round = farFiles
    ? {
        farHalfM: meta.farHalfM!,
        far: { n: farFiles.far.n, heights: decodeHeights(f!, farFiles.far.n, farFiles.far.min) },
        farCover: decodeCover(fc!, farFiles.farCover.n),
      }
    : null;
  if (round) join(fine, meta.halfM, round.far, round.farHalfM);
  const every = tier.grid / finest;
  const n = (fine.n - 1) / every + 1;
  const near: Square = { n, heights: every === 1 ? fine.heights : new Float32Array(n * n) };
  if (every > 1) for (let i = 0; i < n * n; i++) near.heights[i] = fine.heights[Math.floor(i / n) * every * fine.n + (i % n) * every]!;
  return {
    quality,
    tier,
    halfM: meta.halfM,
    marginM: meta.marginM,
    ...(meta.box ? { box: meta.box } : {}),
    near,
    fine,
    round,
    cover: decodeCover(c!, files.cover.n),
    credits: meta.credits,
    bytes: wanted.reduce((sum, x) => sum + x.bytes, 0),
  };
}

/** The land's slope as x and z of its unit normal, two signed bytes a point, and each half-size level after it. */
export function normalLevels({ n, heights }: Square, half: number): { n: number; data: Int8Array }[] {
  const step = (2 * half) / (n - 1);
  let level = { n, data: new Int8Array(n * n * 2) };
  for (let r = 0; r < n; r++) {
    const [up, down] = [Math.max(0, r - 1) * n, Math.min(n - 1, r + 1) * n];
    for (let c = 0; c < n; c++) {
      const [left, right] = [Math.max(0, c - 1), Math.min(n - 1, c + 1)];
      const x = heights[r * n + left]! - heights[r * n + right]!;
      const z = heights[up + c]! - heights[down + c]!;
      const k = 127 / Math.sqrt(x * x + z * z + 4 * step * step);
      level.data[(r * n + c) * 2] = Math.round(x * k);
      level.data[(r * n + c) * 2 + 1] = Math.round(z * k);
    }
  }
  const levels = [level];
  while (level.n > 1) {
    const from = level;
    const m = from.n >> 1;
    const data = new Int8Array(m * m * 2);
    for (let r = 0; r < m; r++) {
      for (let c = 0; c < m; c++) {
        for (let k = 0; k < 2; k++) {
          const i = (r * 2 * from.n + c * 2) * 2 + k;
          data[(r * m + c) * 2 + k] =
            (from.data[i]! + from.data[i + 2]! + from.data[i + from.n * 2]! + from.data[i + from.n * 2 + 2]!) >> 2;
        }
      }
    }
    level = { n: m, data };
    levels.push(level);
  }
  return levels;
}
