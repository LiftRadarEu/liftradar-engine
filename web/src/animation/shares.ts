// Long work done a share at a time, so a page that's loading still draws its frames and answers touches.

const SHARE_MS = 10; // less than a frame of a phone's time

/** Does `step`, which takes on so many rows and says whether they were the last, `paused` between the shares. `paused`
 * says whether to give up; false then, true when it's all done. */
export async function inShares(step: (rows: number) => boolean, paused: () => Promise<boolean>) {
  let rows = 4;
  for (;;) {
    const from = performance.now();
    if (step(rows)) return true;
    // As many as take a share, going by these; at most twice, as the first few can be quicker than the rest.
    const took = Math.max(0.1, performance.now() - from);
    rows = Math.max(1, Math.round(rows * Math.min(2, SHARE_MS / took)));
    if (await paused()) return false;
  }
}

/** Runs `work` to its end, `paused` whenever a share of time has gone by at one of its yields; null when given up. */
export async function finished<T>(work: Generator<void, T>, paused: () => Promise<boolean>): Promise<T | null> {
  let from = performance.now();
  for (;;) {
    const next = work.next();
    if (next.done) return next.value;
    if (performance.now() - from < SHARE_MS) continue;
    if (await paused()) return null;
    from = performance.now();
  }
}

/** Runs `work` to its end at once. */
export function atOnce<T>(work: Generator<void, T>): T {
  for (;;) {
    const next = work.next();
    if (next.done) return next.value;
  }
}
