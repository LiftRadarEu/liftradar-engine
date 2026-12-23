// Draws the alpine map's land (alpineLand.ts): the near square in pieces, each in the detail its distance needs,
// the mountains round it to the horizon if the pack has them, and the forest, a tree at a time close by. terrainLayer.ts draws
// it in place of its own grid, with its own textures (the pistes, what's picked) as group 0.
import { type AlpineLand, normalLevels, type Square } from './alpineLand.ts';
import { ALPINE_SHADOW_WGSL, ALPINE_WGSL, CHUNK } from './alpineShaders.ts';
import { type Forest, PLOT_M, type Plot, spruce, TREE_BYTES } from './alpineTrees.ts';
import { frustum } from './cull.ts';
import { uniformBuffer } from './shaderBindings.ts';

const STRIDES = [1, 2, 4, 8, 16]; // every how many points a piece is drawn at
const SIDE = CHUNK + 1;
const LIGHT: GPUTextureFormat = 'rgba8unorm';

type Vec3 = readonly [number, number, number];
type Piece = { col: number; row: number; middle: Vec3; radius: number };

/** The square cut in pieces, with a ball round each; those wholly inside `hole` metres of the middle left out. */
function pieces({ n, heights }: Square, half: number, hole = 0): Piece[] {
  const step = (2 * half) / (n - 1);
  const out: Piece[] = [];
  for (let row = 0; row < n - 1; row += CHUNK) {
    for (let col = 0; col < n - 1; col += CHUNK) {
      const [x0, z0] = [col * step - half, row * step - half];
      const [x1, z1] = [Math.min(half, x0 + CHUNK * step), Math.min(half, z0 + CHUNK * step)];
      if (Math.max(-x0, x1, -z0, z1) < hole) continue;
      let low = Infinity;
      let high = -Infinity;
      for (let r = row; r <= Math.min(n - 1, row + CHUNK); r += 2) {
        for (let c = col; c <= Math.min(n - 1, col + CHUNK); c += 2) {
          const h = heights[r * n + c]!;
          if (h < low) low = h;
          if (h > high) high = h;
        }
      }
      const middle: Vec3 = [(x0 + x1) / 2, (low + high) / 2, (z0 + z1) / 2];
      out.push({ col, row, middle, radius: Math.hypot(x1 - x0, high - low, z1 - z0) / 2 });
    }
  }
  return out;
}

/** A piece's triangles at every `stride`-th point, with its skirt. */
function pieceIndices(stride: number): Uint16Array {
  const out: number[] = [];
  const at = (r: number, c: number) => r * SIDE + c;
  for (let r = 0; r < CHUNK; r += stride) {
    for (let c = 0; c < CHUNK; c += stride) {
      const [a, b, d, e] = [at(r, c), at(r, c + stride), at(r + stride, c), at(r + stride, c + stride)];
      out.push(a, b, d, d, b, e);
    }
  }
  for (let k = 0; k < CHUNK; k += stride) {
    for (const [a, b] of [
      [at(0, k), at(0, k + stride)],
      [at(CHUNK, k), at(CHUNK, k + stride)],
      [at(k, 0), at(k + stride, 0)],
      [at(k, CHUNK), at(k + stride, CHUNK)],
    ] as const) {
      const under = SIDE * SIDE;
      out.push(a, b, a + under, a + under, b, b + under);
    }
  }
  return Uint16Array.from(out);
}

/** `growing`: there are plots in view not planted yet, so the next frame is worth drawing though nothing moved. */
export type AlpineStats = { trees: number; triangles: number; growing: boolean };

const SHADE_ROWS = 256;
const LIGHT_PX = 3072; // a side of the near light map, at most
const PLANT_MS = 5;
const PLOTS_KEPT = 700;

export function createAlpineLayer(
  device: GPUDevice,
  formats: { color: GPUTextureFormat; depth: GPUTextureFormat; samples: number },
  terrainLayout: GPUBindGroupLayout,
  land: AlpineLand,
  forest: Forest,
) {
  const { tier, halfM, near } = land;
  const { TEXTURE_BINDING, COPY_DST, RENDER_ATTACHMENT } = GPUTextureUsage;
  // Without mountains round it, a stand-in no wider than the square, which is never drawn.
  const { farHalfM, far, farCover } = land.round ?? {
    farHalfM: halfM,
    far: { n: 2, heights: new Float32Array(4) },
    farCover: { n: 1, rgba: new Uint8Array(4) },
  };
  const heightTexture = ({ n, heights }: Square) => {
    const texture = device.createTexture({ size: [n, n], format: 'r32float', usage: TEXTURE_BINDING | COPY_DST });
    device.queue.writeTexture({ texture }, heights as Float32Array<ArrayBuffer>, { bytesPerRow: n * 4 }, [n, n]);
    return texture.createView();
  };
  const normalTexture = (square: Square, half: number) => {
    const levels = normalLevels(square, half);
    const texture = device.createTexture({
      size: [square.n, square.n],
      format: 'rg8snorm',
      mipLevelCount: levels.length,
      usage: TEXTURE_BINDING | COPY_DST,
    });
    levels.forEach(({ n, data }, mipLevel) => {
      device.queue.writeTexture({ texture, mipLevel }, data as Int8Array<ArrayBuffer>, { bytesPerRow: n * 2 }, [n, n]);
    });
    return texture.createView();
  };
  const coverTexture = ({ n, rgba }: { n: number; rgba: Uint8Array }) => {
    const texture = device.createTexture({ size: [n, n], format: LIGHT, usage: TEXTURE_BINDING | COPY_DST });
    device.queue.writeTexture({ texture }, rgba as Uint8Array<ArrayBuffer>, { bytesPerRow: n * 4 }, [n, n]);
    return texture.createView();
  };
  const lightTexture = (size: number) => ({
    size,
    view: device.createTexture({ size: [size, size], format: LIGHT, usage: TEXTURE_BINDING | RENDER_ATTACHMENT }).createView(),
  });
  const heights = heightTexture(near);
  const farHeights = heightTexture(far);
  const light = lightTexture(Math.min(LIGHT_PX, (near.n - 1) * tier.light));
  const farLight = lightTexture(far.n - 1);

  // Group 1, beside terrain.wgsl's own.
  const both = GPUShaderStage.VERTEX | GPUShaderStage.FRAGMENT;
  const layout = device.createBindGroupLayout({
    entries: [
      { binding: 0, visibility: both, buffer: { type: 'uniform' } },
      { binding: 1, visibility: both, texture: { sampleType: 'unfilterable-float' } },
      ...[2, 3, 4, 5, 6].map((binding) => ({ binding, visibility: both, texture: { sampleType: 'float' as const } })),
      { binding: 7, visibility: both, sampler: { type: 'filtering' } },
    ],
  });
  const params = new Float32Array(8);
  const paramsBuffer = uniformBuffer(device, params.buffer);
  const bind = device.createBindGroup({
    layout,
    entries: [
      { binding: 0, resource: { buffer: paramsBuffer } },
      { binding: 1, resource: farHeights },
      { binding: 2, resource: normalTexture(land.fine, halfM) },
      { binding: 3, resource: normalTexture(far, farHalfM) },
      { binding: 4, resource: coverTexture(land.cover) },
      { binding: 5, resource: coverTexture(farCover) },
      { binding: 6, resource: farLight.view },
      {
        binding: 7,
        resource: device.createSampler({
          magFilter: 'linear',
          minFilter: 'linear',
          mipmapFilter: 'linear',
          maxAnisotropy: tier.light > 1 ? 4 : 1,
        }),
      },
    ],
  });

  const module = device.createShaderModule({ code: ALPINE_WGSL });
  const pipelineLayout = device.createPipelineLayout({ bindGroupLayouts: [terrainLayout, layout] });
  const pipeline = (vertex: string, fragment: string, buffers: GPUVertexBufferLayout[]) =>
    device.createRenderPipeline({
      layout: pipelineLayout,
      vertex: { module, entryPoint: vertex, buffers },
      fragment: { module, entryPoint: fragment, targets: [{ format: formats.color }] },
      primitive: { topology: 'triangle-list' },
      multisample: { count: formats.samples },
      depthStencil: { format: formats.depth, depthWriteEnabled: true, depthCompare: 'less' },
    });
  const pieceBuffer: GPUVertexBufferLayout = {
    arrayStride: 16,
    stepMode: 'instance',
    attributes: [{ shaderLocation: 0, offset: 0, format: 'float32x4' }],
  };
  const nearPipeline = pipeline('nearVertex', 'nearFragment', [pieceBuffer]);
  const farPipeline = pipeline('farVertex', 'farFragment', [pieceBuffer]);
  const treePipeline = pipeline('treeVertex', 'treeFragment', [
    {
      arrayStride: 20,
      attributes: [
        { shaderLocation: 0, offset: 0, format: 'float32x3' },
        { shaderLocation: 1, offset: 12, format: 'float32x2' },
      ],
    },
    { arrayStride: TREE_BYTES, stepMode: 'instance', attributes: [{ shaderLocation: 2, offset: 0, format: 'uint16x4' }] },
  ]);

  const buffer = (data: ArrayBufferView<ArrayBuffer>, usage: number) => {
    const made = device.createBuffer({ size: Math.ceil(data.byteLength / 4) * 4, usage: usage | GPUBufferUsage.COPY_DST });
    device.queue.writeBuffer(made, 0, data);
    return made;
  };
  const indices = STRIDES.map((stride) => {
    const list = pieceIndices(stride);
    return { count: list.length, buffer: buffer(list as Uint16Array<ArrayBuffer>, GPUBufferUsage.INDEX) };
  });
  const model = (tiers: number, sides: number) => {
    const mesh = spruce(tiers, sides);
    return { count: mesh.length / 5, buffer: buffer(mesh as Float32Array<ArrayBuffer>, GPUBufferUsage.VERTEX) };
  };
  const [fineTree, plainTree] = [model(4, 7), model(2, 4)];
  // The plots planted so far; the nearest few a frame, so a new view fills in without a stutter.
  const planted = new Map<Plot, { count: number; buffer: GPUBuffer | null; usedAt: number }>();
  let frame = 0;
  const plantPlot = (plot: Plot) => {
    const trees = plot.trees();
    const made = {
      count: trees.length / 4,
      buffer: trees.length ? buffer(trees as Uint16Array<ArrayBuffer>, GPUBufferUsage.VERTEX) : null,
      usedAt: frame,
    };
    planted.set(plot, made);
    return made;
  };

  const squares = [
    { pieces: pieces(near, halfM), step: (2 * halfM) / (near.n - 1), pipeline: nearPipeline },
    { pieces: land.round ? pieces(far, farHalfM, halfM) : [], step: (2 * farHalfM) / (far.n - 1), pipeline: farPipeline },
  ].map((square) => {
    const data = new Float32Array(Math.max(1, square.pieces.length) * 4);
    return { ...square, data, buffer: buffer(data, GPUBufferUsage.VERTEX) };
  });

  // The shadows, worked out again only when the sun has moved.
  const top = Math.max(
    near.heights.reduce((a, b) => Math.max(a, b), 0),
    far.heights.reduce((a, b) => Math.max(a, b), 0),
  );
  const shadowModule = device.createShaderModule({ code: ALPINE_SHADOW_WGSL });
  const shadowPipeline = device.createRenderPipeline({
    layout: 'auto',
    vertex: { module: shadowModule, entryPoint: 'fullScreen' },
    fragment: { module: shadowModule, entryPoint: 'shadowFragment', targets: [{ format: LIGHT }] },
  });
  const shadows = [
    { target: light, half: halfM, startM: tier.grid },
    { target: farLight, half: farHalfM, startM: (2 * farHalfM) / (far.n - 1) },
  ].map((s) => {
    const uniforms = uniformBuffer(device, new ArrayBuffer(48));
    const group = device.createBindGroup({
      layout: shadowPipeline.getBindGroupLayout(0),
      entries: [
        { binding: 0, resource: { buffer: uniforms } },
        { binding: 1, resource: heights },
        { binding: 2, resource: farHeights },
      ],
    });
    return { ...s, uniforms, group };
  });
  let litBy = '';
  let detail = 1;
  const stats: AlpineStats = { trees: 0, triangles: 0, growing: false };

  return {
    heights,
    light: light.view,
    stats,
    /** How much of the tier's detail to draw, 1 all of it: less brings the trees and the finest land closer in. */
    setDetail(to: number) {
      detail = to;
    },
    shade(sun: Vec3) {
      const key = sun.map((v) => v.toFixed(4)).join();
      if (key === litBy) return;
      litBy = key;
      for (const s of shadows) {
        const values = [...sun, s.half, halfM, farHalfM, near.n, far.n, s.target.size, top, s.startM, 0];
        device.queue.writeBuffer(s.uniforms, 0, Float32Array.from(values));
        // In bands, each its own piece of work: a wide resort's whole map at once can be too long for a weak GPU's watchdog.
        const { size } = s.target;
        for (let y = 0; y < size; y += SHADE_ROWS) {
          const encoder = device.createCommandEncoder();
          const colorAttachments = [{ view: s.target.view, loadOp: y ? ('load' as const) : ('clear' as const), storeOp: 'store' as const }];
          const pass = encoder.beginRenderPass({ colorAttachments });
          pass.setPipeline(shadowPipeline);
          pass.setBindGroup(0, s.group);
          pass.setScissorRect(0, y, size, Math.min(SHADE_ROWS, size - y));
          pass.draw(3);
          pass.end();
          device.queue.submit([encoder.finish()]);
        }
      }
    },
    draw(pass: GPURenderPassEncoder, terrain: GPUBindGroup, viewProj: ArrayLike<number>, eye: Vec3) {
      const treesM = tier.treesM * detail;
      params.set([halfM, farHalfM, far.n, treesM, land.round ? HAZE_M : HAZE_M * 2.5, forest.base, land.round ? 0 : 1]);
      device.queue.writeBuffer(paramsBuffer, 0, params);
      const seen = frustum(viewProj);
      pass.setBindGroup(0, terrain);
      pass.setBindGroup(1, bind);
      stats.trees = 0;
      stats.triangles = 0;
      for (const square of squares) {
        // The far land is as many times coarser as its step is longer.
        const lodM = tier.lodM * detail * (square.step / tier.grid);
        const lists: Piece[][] = STRIDES.map(() => []);
        for (const piece of square.pieces) {
          if (!seen(piece.middle, piece.radius)) continue;
          const away = Math.max(1, Math.hypot(...piece.middle.map((v, i) => v - eye[i]!)) - piece.radius);
          lists[Math.min(STRIDES.length - 1, Math.max(0, Math.ceil(Math.log2(away / lodM))))]!.push(piece);
        }
        let at = 0;
        lists.forEach((list, k) => {
          for (const { col, row } of list) square.data.set([col, row, square.step * STRIDES[k]! * 1.5, 0], at++ * 4);
        });
        if (!at) continue;
        device.queue.writeBuffer(square.buffer, 0, square.data, 0, at * 4);
        pass.setPipeline(square.pipeline);
        pass.setVertexBuffer(0, square.buffer);
        let first = 0;
        lists.forEach((list, k) => {
          if (!list.length) return;
          pass.setIndexBuffer(indices[k]!.buffer, 'uint16');
          pass.drawIndexed(indices[k]!.count, list.length, 0, 0, first);
          stats.triangles += (indices[k]!.count / 3) * list.length;
          first += list.length;
        });
      }
      pass.setPipeline(treePipeline);
      let using: typeof fineTree | null = null;
      frame++;
      const near = forest.plots
        .map((plot) => ({ plot, away: Math.hypot(...plot.middle.map((v, i) => v - eye[i]!)) }))
        .filter(({ plot, away }) => away - PLOT_M < treesM && seen(plot.middle, PLOT_M))
        .sort((a, b) => a.away - b.away);
      const started = performance.now();
      stats.growing = false;
      for (const { plot, away } of near) {
        let grown = planted.get(plot);
        if (!grown) {
          if (performance.now() - started > PLANT_MS) {
            stats.growing = true;
            continue;
          }
          grown = plantPlot(plot);
        }
        grown.usedAt = frame;
        if (!grown.buffer) continue;
        const tree = away - PLOT_M * 0.7 < tier.fineTreesM * detail ? fineTree : plainTree;
        if (tree !== using) {
          using = tree;
          pass.setVertexBuffer(0, tree.buffer);
        }
        // Thinned with distance, never under two in five.
        const count = Math.ceil(grown.count * Math.max(0.4, Math.min(1, 1.35 - away / treesM)));
        pass.setVertexBuffer(1, grown.buffer);
        pass.draw(tree.count, count);
        stats.trees += count;
        stats.triangles += (tree.count / 3) * count;
      }
      // Those not seen for the longest make room.
      if (planted.size > PLOTS_KEPT) {
        const old = [...planted].sort((a, b) => a[1].usedAt - b[1].usedAt).slice(0, planted.size - PLOTS_KEPT);
        for (const [plot, { buffer: gone, usedAt }] of old) {
          if (usedAt === frame) break;
          planted.delete(plot);
          gone?.destroy();
        }
      }
    },
  };
}
export type AlpineLayer = ReturnType<typeof createAlpineLayer>;

const HAZE_M = 21000; // how far the air is seen through, before look.json's haze; clearer over a square alone
