import { expect, it } from 'vitest';
import { alongPistes, hutHouses } from './huts.ts';
import type { Eatery } from './towns.ts';

const eatery = (name: string, x: number, z: number, inVillage = false): Eatery => ({ name, kind: 'hut', inVillage, at: [x, 0, z] });

it('keeps what is along the pistes, and in a village only what is right by one', () => {
  const kept = alongPistes(
    [
      eatery('by the piste', 500, 150),
      eatery('far', 500, 400),
      eatery('at the lift', 3000, 100),
      eatery('in the village', 500, 100, true),
      eatery('at the village slope', 500, 30, true),
      eatery('village lift', 3000, 100, true),
    ],
    [
      [
        [0, 0, 0],
        [1000, 0, 0],
      ],
    ],
    [[3000, 0, 0]],
  );
  expect(kept.map((e) => e.name)).toEqual(['by the piste', 'at the lift', 'at the village slope']);
});

it('has a hut look down the slope', () => {
  const [house] = hutHouses([eatery('hut', 0, 0)], (x) => -x); // down to the east
  expect(house!.yaw).toBeCloseTo(Math.PI / 2);
});
