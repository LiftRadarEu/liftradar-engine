// The alpine map's forest: a tree every few metres wherever the cover says there is forest, off the pistes,
// lifts and houses, in square plots the layer draws by their distance, each planted when the camera first comes
// near (a wide resort has millions of trees). The same trees on every visit.
import type { AlpineLand } from './alpineLand.ts';
import { squareAt } from './alpineLand.ts';

export const PLOT_M = 400;
/** u16 x, z over the near square, y in 0.1 m over `base`, then the height (high byte, 0.15 m) and a seed. */
export const TREE_BYTES = 8;
/** A plot with any forest on it: `trees` plants it, evenly thinned if only its first so many are drawn. */
export type Plot = { middle: [number, number, number]; trees(): Uint16Array };
export type Forest = { plots: Plot[]; base: number };

/** Whether nothing may grow at x, z. */
export type Kept = (x: number, z: number) => boolean;

const LEAST = 0.25; // less forest than this in a cell grows no tree

function randomFrom(seed: number) {
  let state = seed | 0;
  return () => {
    state = (state + 0x6d2b79f5) | 0;
    let t = Math.imul(state ^ (state >>> 15), 1 | state);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

export function growForest(land: AlpineLand, kept: Kept): Forest {
  const { cover, halfM, near, tier } = land;
  const across = Math.ceil((2 * halfM) / PLOT_M);
  const per = Math.floor(PLOT_M / tier.treeStepM);
  const step = PLOT_M / per;
  const base = near.heights.reduce((a, b) => Math.min(a, b), Infinity);
  // A plot's places in a shuffled order, so its first so many are spread over it all.
  const order = Uint32Array.from({ length: per * per }, (_, k) => k);
  const shuffle = randomFrom(1);
  for (let i = order.length - 1; i > 0; i--) {
    const j = Math.floor(shuffle() * (i + 1));
    [order[i], order[j]] = [order[j]!, order[i]!];
  }
  const cell = (2 * halfM) / (cover.n - 1);
  const densityAt = (x: number, z: number) =>
    cover.rgba[(Math.round((z + halfM) / cell) * cover.n + Math.round((x + halfM) / cell)) * 4]! / 255;

  const plant = (row: number, col: number) => {
    const random = randomFrom(row * 7919 + col * 104729 + 17);
    const trees = new Uint16Array(order.length * 4);
    let count = 0;
    for (const k of order) {
      const x = col * PLOT_M - halfM + ((k % per) + random()) * step;
      const z = row * PLOT_M - halfM + (Math.floor(k / per) + random()) * step;
      const [chance, seed, turn] = [random(), random(), random()];
      if (x >= halfM || z >= halfM) continue;
      const density = densityAt(x, z);
      if (density < LEAST || chance > density * 1.3 || kept(x, z)) continue;
      const y = squareAt(near, halfM, x, z);
      // Smaller at the forest's edge, and towards the treeline.
      const tall = (9 + seed * 13) * (0.55 + 0.45 * density) * (1 - 0.45 * Math.min(1, Math.max(0, (y - 1500) / 600)));
      trees[count * 4] = ((x + halfM) / (2 * halfM)) * 65535;
      trees[count * 4 + 1] = ((z + halfM) / (2 * halfM)) * 65535;
      trees[count * 4 + 2] = (y - base) * 10;
      trees[count * 4 + 3] = (Math.min(255, Math.round(tall / 0.15)) << 8) | Math.floor(turn * 256);
      count++;
    }
    return trees.subarray(0, count * 4);
  };

  const plots: Plot[] = [];
  for (let row = 0; row < across; row++) {
    for (let col = 0; col < across; col++) {
      const [x0, z0] = [col * PLOT_M - halfM, row * PLOT_M - halfM];
      let wooded = false;
      for (let z = z0; z <= Math.min(halfM, z0 + PLOT_M) && !wooded; z += cell) {
        for (let x = x0; x <= Math.min(halfM, x0 + PLOT_M) && !wooded; x += cell) wooded = densityAt(x, z) >= LEAST;
      }
      if (!wooded) continue;
      const [x, z] = [x0 + PLOT_M / 2, z0 + PLOT_M / 2];
      plots.push({ middle: [x, squareAt(near, halfM, x, z), z], trees: () => plant(row, col) });
    }
  }
  return { plots, base };
}

/** A spruce one metre tall: `tiers` cones of `sides`, each vertex x, y, z and its slope outwards. */
export function spruce(tiers: number, sides: number): Float32Array {
  const out: number[] = [];
  for (let t = 0; t < tiers; t++) {
    const low = 0.06 + (t / tiers) * 0.82;
    const high = tiers === 1 ? 1 : Math.min(1, low + 1.55 / (tiers + 0.55));
    const wide = 0.21 * (1 - (t / tiers) * 0.78);
    for (let s = 0; s < sides; s++) {
      const turn = (k: number) => ((k + t * 0.5) / sides) * 2 * Math.PI;
      const [a, b] = [turn(s), turn(s + 1)];
      const m = (a + b) / 2;
      const vertex = (x: number, y: number, z: number, n: number) => out.push(x, y, z, Math.cos(n), Math.sin(n));
      vertex(Math.cos(a) * wide, low, Math.sin(a) * wide, a);
      vertex(Math.cos(b) * wide, low, Math.sin(b) * wide, b);
      vertex(0, high, 0, m);
    }
  }
  return Float32Array.from(out);
}
