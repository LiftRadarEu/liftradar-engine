import { expect, it } from 'vitest';
import { atOnce, finished, inShares } from './shares.ts';

const going = async () => false;
const gone = async () => true;

it('does every row, a share at a time, till the last or till told to give up', async () => {
  let done = 0;
  const step = (rows: number) => {
    done += rows;
    return done >= 100;
  };
  expect(await inShares(step, going)).toBe(true);
  expect(done).toBeGreaterThanOrEqual(100);
  done = 0;
  expect(await inShares(step, gone)).toBe(false);
  expect(done).toBe(4);
});

it('runs work with places to stop at to what it returns', async () => {
  function* work() {
    let sum = 0;
    for (let k = 0; k < 5; k++) {
      const until = performance.now() + 4;
      while (performance.now() < until);
      sum += k;
      yield;
    }
    return sum;
  }
  let pauses = 0;
  const counted = async () => ++pauses < 0;
  expect(await finished(work(), counted)).toBe(10);
  expect(pauses).toBeGreaterThan(0);
  expect(await finished(work(), gone)).toBeNull();
  expect(atOnce(work())).toBe(10);
});
