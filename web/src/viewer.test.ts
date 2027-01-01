import { expect, test, vi } from 'vitest';
import type { ResortPick } from './animation/resort';
import { mountResort, type Picked } from './viewer';

// What the engine's view was made with: the viewer's own callbacks, called here as the view does on a click.
const made = vi.hoisted(() => ({ onPick: (_: unknown) => {} }));
vi.mock('./animation/resort', () => ({
  createResortViewer: (_: unknown, options: typeof made) => {
    made.onPick = options.onPick;
    return {};
  },
}));

/** What the page is told of a lift with these facts. */
function told(facts: object): Picked | null {
  const onPick = vi.fn<(picked: Picked | null) => void>();
  mountResort(document.createElement('canvas'), { resort: 'at/hintertux', onPick });
  const lift = { kind: 'chair', id: 'way/1', line: [], type: 'chair_lift', seats: 6, ...facts };
  made.onPick({ kind: 'lift', lift, info: { lengthM: 1000 }, x: 1, y: 2 } as unknown as ResortPick);
  return onPick.mock.calls[0]?.[0] ?? null;
}

test('a picked lift says it has a bubble and heated seats, when it has', () => {
  expect(told({ bubble: true, heating: true })).toMatchObject({ kind: 'lift', seats: 6, bubble: true, heating: true, lengthM: 1000 });
  const without = told({});
  expect(without).toMatchObject({ kind: 'lift', seats: 6 });
  expect(without).not.toHaveProperty('bubble');
  expect(without).not.toHaveProperty('heating');
});
