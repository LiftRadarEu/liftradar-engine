// How fast the alpine map draws: each quality turning over the forest, the frame rate let free.
//   node tools/pace.mjs [country/id] [lon,lat]
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright-core';
import { createServer } from 'vite';

const [resort = 'at/hintertux', at = '11.675,47.1'] = process.argv.slice(2);
const server = await createServer({
  root: resolve(dirname(fileURLToPath(import.meta.url)), '..'),
  logLevel: 'error',
  server: { port: 0, host: '127.0.0.1' },
});
await server.listen();
const browser = await chromium.launch({
  channel: 'chrome',
  args: ['--enable-unsafe-webgpu', '--disable-frame-rate-limit', '--disable-gpu-vsync'],
});
try {
  // One at a time, so they don't share the GPU. A phone's screen for the lower two too.
  for (const [quality, width, height, deviceScaleFactor] of [
    ['high', 1700, 900, 2],
    ['medium', 1700, 900, 2],
    ['medium', 390, 1300, 3],
    ['low', 390, 1300, 3],
  ]) {
    const tab = await browser.newPage({ viewport: { width, height }, deviceScaleFactor });
    const start = Date.now();
    await tab.goto(
      `${server.resolvedUrls.local[0]}dev/resort.html?r=${resort}&labels=places&quality=${quality}&zoom=0.22&at=${at}&pitch=12&turn=2`,
    );
    await tab.waitForFunction(() => /ready|failed/i.test(document.title), null, { timeout: 40000 });
    const ready = Date.now() - start - 1500; // the page says so that much later
    await tab.waitForTimeout(5000);
    console.log(
      `${quality} ${width}x${height}@${deviceScaleFactor}: ready ${ready} ms`,
      await tab.evaluate(() => document.querySelector('#status').textContent.replace(/\s+/g, ' ')),
    );
    await tab.close();
  }
} finally {
  await browser.close();
  await server.close();
}
