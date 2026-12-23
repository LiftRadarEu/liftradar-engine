import { expect, test } from 'vitest';
import { type AlpineLand, decodeHeights, normalLevels, squareAt, TIERS } from './alpineLand.ts';
import { growForest, PLOT_M } from './alpineTrees.ts';

/** tools/alpine/pack.py's write_heights, before the gzip. */
function encode(heights: number[], n: number, min: number) {
  const q = heights.map((h) => Math.round((h - min) * 10));
  const out = new Uint8Array(n * n * 2);
  q.forEach((v, i) => {
    const [row, col] = [i >= n, i % n > 0];
    const guess = row && col ? q[i - 1]! + q[i - n]! - q[i - n - 1]! : col ? q[i - 1]! : row ? q[i - n]! : 0;
    const off = (v - guess) & 0xffff;
    out[i] = off & 255;
    out[n * n + i] = off >> 8;
  });
  return out;
}

test('heights come back as packed, cliffs too', () => {
  const n = 5;
  const heights = Array.from({ length: n * n }, (_, i) => 500 + ((i * 7919) % 3000) + (i % 10) / 10);
  const back = decodeHeights(encode(heights, n, 500), n, 500);
  heights.forEach((h, i) => {
    expect(back[i]).toBeCloseTo(h, 1);
  });
  expect(() => decodeHeights(new Uint8Array(3), n, 0)).toThrow();
});

test('normals lean downhill, down to one point', () => {
  const n = 9;
  const heights = Float32Array.from({ length: n * n }, (_, i) => (i % n) * 10); // rising east, 45 degrees
  const levels = normalLevels({ n, heights }, 40);
  const middle = (4 * n + 4) * 2;
  expect(levels[0]!.data[middle]).toBe(-90); // 127 · sin 45°
  expect(levels[0]!.data[middle + 1]).toBe(0);
  expect(levels.map((l) => l.n)).toEqual([9, 4, 2, 1]);
});

test('trees stand on the land, in the forest, off what is kept clear, the same each time', () => {
  const halfM = 400;
  const n = 81;
  const near = { n, heights: Float32Array.from({ length: n * n }, (_, i) => 1000 + (i % n)) };
  // Forest on the west half.
  const cover = { n, rgba: Uint8Array.from({ length: n * n * 4 }, (_, i) => (i % 4 === 0 && (i / 4) % n < 40 ? 255 : 0)) };
  const land = { halfM, near, cover, tier: TIERS.high } as AlpineLand;
  const forest = growForest(land, (_, z) => Math.abs(z) < 20);
  expect(forest.plots.length).toBe(2);
  const plot = forest.plots[0]!;
  const trees = plot.trees();
  expect(trees).toEqual(plot.trees());
  expect(trees.length / 4).toBeGreaterThan((PLOT_M / TIERS.high.treeStepM) ** 2 * 0.8);
  for (let i = 0; i < trees.length; i += 4) {
    const [x, z] = [(trees[i]! / 65535) * 2 * halfM - halfM, (trees[i + 1]! / 65535) * 2 * halfM - halfM];
    expect(x).toBeLessThan(5);
    expect(Math.abs(z)).toBeGreaterThan(19.9);
    expect(Math.abs(trees[i + 2]! / 10 + forest.base - squareAt(near, halfM, x, z))).toBeLessThan(0.2);
  }
});
