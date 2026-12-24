import { expect, test } from 'vitest';
import * as core from '../core/wasm/core.js';
import { paintedBits } from './alpineLand.ts';

/** A pack 1 km across, flat at 500 m, forest all over: tools/alpine/pack.py's files, before the gzip. */
function flatPack() {
  const [n, m] = [101, 51];
  const file = (file: string, n: number) => ({ file, n, min: 500, bytes: 10 });
  const meta = JSON.stringify({
    v: 1,
    halfM: 500,
    marginM: 100,
    box: [11, 47, 11.1, 47.1],
    credits: [],
    heights: { 10: file('h10.gz', n), 20: file('h20.gz', m) },
    cover: { 10: file('c10.gz', n), 20: file('c20.gz', m) },
  });
  const pack = core.AlpinePack.read(meta, 'low')!;
  expect(pack.files()).toEqual(['h20.gz', 'c20.gz']);
  pack.provide(0, new Uint8Array(m * m * 2));
  pack.provide(
    1,
    Uint8Array.from({ length: m * m * 4 }, (_, i) => (i < m * m ? 255 : 0)),
  );
  return pack;
}

test('a pack read, planted off what is painted, and seen', () => {
  const pack = flatPack();
  expect(Array.from(pack.box!)).toEqual([11, 47, 11.1, 47.1]);
  const land = pack.land();
  expect([land.n, land.heights()[7], land.coverN, land.farHalfM]).toEqual([51, 500, 51, undefined]);
  expect(Array.from(land.normals().sizes)).toEqual([51, 25, 12, 6, 3, 1]);
  // The north half is painted.
  const [width, height] = [8, 8];
  const data = Uint8ClampedArray.from({ length: width * height * 4 }, (_, i) => (i < width * 4 * 4 && i % 4 === 0 ? 200 : 255));
  land.growForest(new Float64Array(0), width, paintedBits({ data, width, height }));
  expect(land.plots).toBe(9);
  const trees = Array.from({ length: 9 }, (_, k) => Array.from(land.plant(k))).flat();
  expect(trees.length).toBeGreaterThan(4000);
  for (let i = 0; i < trees.length; i += 4) expect(trees[i + 1]).toBeGreaterThanOrEqual(32767);
  // From straight above, by a matrix that shows everything within 1 km.
  const all = Float64Array.from([1e-3, 0, 0, 0, 0, 0, 1e-4, 0, 0, 1e-3, 0, 0, 0, 0, 0, 1]);
  const seen = land.seen(all, Float64Array.of(0, 1500, 0), 1);
  expect(seen.nearCounts.reduce((a, b) => a + b, 0)).toBe(seen.near.length / 4);
  expect(seen.plots.length).toBe(9 * 3);
  expect(seen.far.length).toBe(0);
  land.free();
});

test('a pack it cannot read is none', () => {
  expect(core.AlpinePack.read('<!doctype html>', 'low')).toBeUndefined();
  expect(() => flatPack().provide(0, new Uint8Array(3))).toThrow();
});
