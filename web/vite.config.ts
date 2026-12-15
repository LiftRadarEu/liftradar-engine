import { fileURLToPath } from 'node:url';
import typegpu from 'unplugin-typegpu/vite';
import type { Plugin } from 'vite';
import wasm from 'vite-plugin-wasm';
import { defineConfig } from 'vitest/config';

// vite-plugin-wasm fetches the .wasm by its URL, which Node can't do; it inlines the file instead for SSR, or when it
// finds a plugin named "vitest", which Vitest 5 no longer has. In the tests it is told the code runs as SSR.
function wasmForTests(): Plugin {
  const plugin = wasm();
  const load = plugin.load as (this: unknown, id: string, options?: { ssr?: boolean }) => unknown;
  return {
    ...plugin,
    load: function (id, options) {
      return load.call(this, id, { ...options, ssr: true });
    },
  } as Plugin;
}

// The engine's dev pages (dev/) and its tests. The engine compiles its "use gpu" functions to WGSL; the
// Rust core (src/core/wasm, from npm run wasm) is imported as an ES module.
export default defineConfig(({ mode }) => ({
  plugins: [typegpu(), mode === 'test' ? wasmForTests() : wasm()],
  resolve: {
    // The dev pages reach the engine through one entry, as an app does; TypeScript sees src/animation-api.d.ts there.
    alias: { '@animation': fileURLToPath(new URL('./src/animation/player.ts', import.meta.url)) },
  },
  server: { fs: { allow: ['..'] } },
  test: { environment: 'jsdom' },
}));
