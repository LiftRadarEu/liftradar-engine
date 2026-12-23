import { expect, it } from 'vitest';
import { frustum, reachOf, simpler } from './cull.ts';
import { model } from './models.ts';

it('sees what is in front of the camera, and a ball reaching in from beside it', () => {
  // The identity: x and y from -1 to 1, z from 0 to 1.
  const seen = frustum([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]);
  expect(seen([0, 0, 0.5], 0.1)).toBe(true);
  expect(seen([1.5, 0, 0.5], 0.6)).toBe(true);
  expect(seen([1.5, 0, 0.5], 0.4)).toBe(false);
  expect(seen([0, 0, -0.5], 0.4)).toBe(false);
});

it('makes a small chair far simpler, but about as big', () => {
  const chair = model('realChair4');
  const less = simpler(chair, 14);
  expect(less.count % 3).toBe(0);
  expect(less.count).toBeGreaterThan(0);
  expect(less.count).toBeLessThan(chair.count / 3);
  expect(Math.abs(reachOf(less) - reachOf(chair))).toBeLessThan(reachOf(chair) * 0.15);
});
