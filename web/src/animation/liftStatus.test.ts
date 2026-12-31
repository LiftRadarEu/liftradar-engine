import { expect, it } from 'vitest';
import type { DayMeta } from './common.ts';
import { buildLifts } from './lifts.ts';
import type { Stage } from './stage.ts';

it('runs a closed lift only while its status is hidden', () => {
  const n = 101;
  const grid = { n, heights: new Float32Array(n * n), x0: -1000, y0: -1000, step: 20 };
  const meta = {
    date: '2026-01-15',
    utc_offset_s: 3600,
    origin: [0, 0],
    unit_m: 1,
    sample_s: 3,
    samples: 0,
    activities: [],
    resort_lifts: [
      {
        id: 'a',
        line: [
          [0, 500],
          [0, -500],
        ],
        kind: 'chair',
        open: false,
      },
    ],
  } as unknown as DayMeta;
  const none = new Float32Array(0);
  const lifts = buildLifts(meta, none, none, 0, 0, 1, grid, 0, 0.6, 1, { followGround: true, variants: true, idleRate: 1 });
  let clock = 0;
  const chairsAfter = (seconds: number) => {
    let places: number[][] = [];
    const stage = { chair: ({ at }: { at: readonly number[] }) => places.push([...at]) } as unknown as Stage;
    for (const end = clock + seconds; clock < end; clock += 0.1) {
      places = [];
      lifts.placeChairs(stage, clock, 0, 0, true, 0.1);
    }
    return places;
  };
  const moved = (a: number[][], b: number[][]) => Math.max(...a.map((p, k) => Math.hypot(...p.map((v, i) => v - b[k]![i]!))));
  const first = chairsAfter(0.1);
  expect(first.length).toBeGreaterThan(0);
  expect(moved(first, chairsAfter(2))).toBeLessThan(0.01);
  lifts.showStatus(false);
  expect(moved(first, chairsAfter(2))).toBeGreaterThan(0.5);
  // Shown again, it comes to a stop.
  lifts.showStatus(true);
  const stopped = chairsAfter(20);
  expect(moved(stopped, chairsAfter(2))).toBeLessThan(0.01);
  lifts.free();
});
