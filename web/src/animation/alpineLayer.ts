// Draws the alpine map's land (alpineLand.ts): the near square in pieces, each in the detail its distance needs,
// the mountains round it to the horizon if the pack has them, and the forest, a tree at a time close by; which of them
// a camera sees is the core's to say (alpine::view). terrainLayer.ts draws it in place of its own grid, with its own
// textures (the pistes, what's picked) as group 0.
import * as core from '../core/wasm/core.js';
import type { AlpineLand } from './alpineLand.ts';
import { ALPINE_ROUND_WGSL } from './alpineShaders.ts';
import {
  ALPINE_LAYOUT,
  ALPINE_SHADOW_LAYOUT,
  ALPINE_SHADOW_WGSL,
  AlpineParams,
  AlpineShadowParams,
  type ShaderBinding,
} from './generated/shaders.ts';
import { bindGroup, bindGroupLayout, uniformBuffer } from './shaderBindings.ts';

const LIGHT: GPUTextureFormat = 'rgba8unorm';
const TREE_BYTES = 8; // a tree's four u16s

type Vec3 = readonly [number, number, number];

/** `growing`: there are plots in view not planted yet, so the next frame is worth drawing though nothing moved. */
export type AlpineStats = { trees: number; triangles: number; growing: boolean };

const SHADE_ROWS = 256;
const LIGHT_PX = 3072; // a side of the near light map, at most
const PLANT_MS = 5;
const PLOTS_KEPT = 700;

/** Group 2 of alpineShaders.ts. */
const FAR_LAYOUT: readonly ShaderBinding[] = [
  { binding: 0, name: 'far', kind: 'uniform' },
  { binding: 1, name: 'farHeights', kind: 'unfilterable' },
  { binding: 2, name: 'farNormals', kind: 'texture' },
  { binding: 3, name: 'farCover', kind: 'texture' },
  { binding: 4, name: 'farLight', kind: 'texture' },
];

export function createAlpineLayer(
  device: GPUDevice,
  formats: { color: GPUTextureFormat; depth: GPUTextureFormat; samples: number },
  terrainLayout: GPUBindGroupLayout,
  land: AlpineLand,
) {
  const { tier, halfM, n: nearN } = land;
  const made = land.core;
  const { TEXTURE_BINDING, COPY_DST, RENDER_ATTACHMENT } = GPUTextureUsage;
  // Without mountains round it, a stand-in no wider than the square, which is never drawn.
  const farHalfM = made.farHalfM ?? halfM;
  const farN = made.farN ?? 2;
  // Half the land there is, east and south: an elongated resort's is a rectangle in the middle of the square.
  const cutM = made.cutM as unknown as [number, number];
  const heightTexture = (n: number, heights: Float32Array) => {
    const texture = device.createTexture({ size: [n, n], format: 'r32float', usage: TEXTURE_BINDING | COPY_DST });
    device.queue.writeTexture({ texture }, heights as Float32Array<ArrayBuffer>, { bytesPerRow: n * 4 }, [n, n]);
    return texture.createView();
  };
  const normalTexture = (normals: core.AlpineNormals) => {
    const { sizes, data } = normals;
    normals.free();
    const [n] = sizes as unknown as [number];
    const texture = device.createTexture({
      size: [n, n],
      format: 'rg8snorm',
      mipLevelCount: sizes.length,
      usage: TEXTURE_BINDING | COPY_DST,
    });
    let offset = 0;
    sizes.forEach((m, mipLevel) => {
      device.queue.writeTexture({ texture, mipLevel }, data as Int8Array<ArrayBuffer>, { offset, bytesPerRow: m * 2 }, [m, m]);
      offset += m * m * 2;
    });
    return texture.createView();
  };
  const coverTexture = (n: number, rgba: Uint8Array) => {
    const texture = device.createTexture({ size: [n, n], format: LIGHT, usage: TEXTURE_BINDING | COPY_DST });
    device.queue.writeTexture({ texture }, rgba as Uint8Array<ArrayBuffer>, { bytesPerRow: n * 4 }, [n, n]);
    return texture.createView();
  };
  const lightTexture = (size: number) => ({
    size,
    view: device.createTexture({ size: [size, size], format: LIGHT, usage: TEXTURE_BINDING | RENDER_ATTACHMENT }).createView(),
  });
  const heights = heightTexture(nearN, land.heights);
  const farHeights = heightTexture(farN, made.farHeights() ?? new Float32Array(4));
  const light = lightTexture(Math.min(LIGHT_PX, (nearN - 1) * tier.light));
  const farLight = lightTexture(farN - 1);

  // Group 1, beside terrain.wgsl's own; group 2, the land round it.
  const layout = bindGroupLayout(device, ALPINE_LAYOUT);
  const nearNormals = normalTexture(made.normals());
  const params = new AlpineParams();
  const paramsBuffer = uniformBuffer(device, params.data);
  const bind = bindGroup(device, layout, ALPINE_LAYOUT, {
    alpine: { buffer: paramsBuffer },
    normals: nearNormals,
    cover: coverTexture(made.coverN, made.cover()),
    smoothClamp: device.createSampler({
      magFilter: 'linear',
      minFilter: 'linear',
      mipmapFilter: 'linear',
      maxAnisotropy: tier.light > 1 ? 4 : 1,
    }),
  });
  const farLayout = bindGroupLayout(device, FAR_LAYOUT);
  const farBuffer = uniformBuffer(device, new ArrayBuffer(8));
  device.queue.writeBuffer(farBuffer, 0, Float32Array.of(farHalfM, farN));
  const farBind = bindGroup(device, farLayout, FAR_LAYOUT, {
    far: { buffer: farBuffer },
    farHeights,
    farNormals: land.round ? normalTexture(made.farNormals()!) : nearNormals,
    farCover: coverTexture(made.farCoverN ?? 1, made.farCover() ?? new Uint8Array(4)),
    farLight: farLight.view,
  });

  const module = device.createShaderModule({ code: ALPINE_ROUND_WGSL });
  const pipelineLayout = device.createPipelineLayout({ bindGroupLayouts: [terrainLayout, layout, farLayout] });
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
    const buffer = device.createBuffer({ size: Math.ceil(data.byteLength / 4) * 4, usage: usage | GPUBufferUsage.COPY_DST });
    device.queue.writeBuffer(buffer, 0, data);
    return buffer;
  };
  const indices = Array.from(core.alpineStrides(), (stride) => {
    const list = core.alpinePieceIndices(stride);
    return { count: list.length, buffer: buffer(list as Uint16Array<ArrayBuffer>, GPUBufferUsage.INDEX) };
  });
  const model = (fine: boolean) => {
    const mesh = core.alpineSpruce(fine);
    return { count: mesh.length / 5, buffer: buffer(mesh as Float32Array<ArrayBuffer>, GPUBufferUsage.VERTEX) };
  };
  const [fineTree, plainTree] = [model(true), model(false)];
  // The plots planted so far; the nearest few a frame, so a new view fills in without a stutter.
  const planted = new Map<number, { count: number; buffer: GPUBuffer | null; usedAt: number }>();
  let frame = 0;
  const plantPlot = (plot: number) => {
    const trees = made.plant(plot);
    const grown = {
      count: trees.length / 4,
      buffer: trees.length ? buffer(trees as Uint16Array<ArrayBuffer>, GPUBufferUsage.VERTEX) : null,
      usedAt: frame,
    };
    planted.set(plot, grown);
    return grown;
  };
  // The pieces of a square seen this frame.
  const pieceList = (n: number) =>
    device.createBuffer({ size: Math.ceil((n - 1) / 64) ** 2 * 16, usage: GPUBufferUsage.VERTEX | GPUBufferUsage.COPY_DST });
  const [nearPieces, farPieces] = [pieceList(nearN), pieceList(farN)];

  // The shadows, worked out again only when the sun has moved.
  const { top } = made;
  const shadowModule = device.createShaderModule({ code: ALPINE_SHADOW_WGSL });
  const shadowLayout = bindGroupLayout(device, ALPINE_SHADOW_LAYOUT);
  const shadowPipeline = device.createRenderPipeline({
    layout: device.createPipelineLayout({ bindGroupLayouts: [shadowLayout] }),
    vertex: { module: shadowModule, entryPoint: 'fullScreen' },
    fragment: { module: shadowModule, entryPoint: 'shadowFragment', targets: [{ format: LIGHT }] },
  });
  const shadows = [
    { target: light, half: halfM, startM: tier.grid },
    { target: farLight, half: farHalfM, startM: (2 * farHalfM) / (farN - 1) },
  ].map((s) => {
    const shadow = new AlpineShadowParams();
    shadow.litHalf = s.half;
    shadow.nearHalf = halfM;
    shadow.farHalf = farHalfM;
    shadow.nearN = nearN;
    shadow.farN = farN;
    shadow.size = s.target.size;
    shadow.top = top;
    shadow.startM = s.startM;
    const reachM = land.round ? [farHalfM, farHalfM] : cutM;
    shadow.reachM = reachM;
    const uniforms = uniformBuffer(device, shadow.data);
    const group = bindGroup(device, shadowLayout, ALPINE_SHADOW_LAYOUT, {
      shadow: { buffer: uniforms },
      nearHeights: heights,
      farHeights,
    });
    // Its rows and columns with land: the rest is never seen.
    const [x, y] = reachM.map((reach) => Math.max(0, Math.floor(((1 - reach / s.half) / 2) * s.target.size) - 2)) as [number, number];
    return { target: s.target, shadow, uniforms, group, x, y };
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
        s.shadow.sunDir = sun;
        device.queue.writeBuffer(s.uniforms, 0, s.shadow.data);
        // In bands, each its own piece of work: a wide resort's whole map at once can be too long for a weak GPU's watchdog.
        const { size } = s.target;
        for (let y = s.y; y < size - s.y; y += SHADE_ROWS) {
          const encoder = device.createCommandEncoder();
          const colorAttachments = [
            { view: s.target.view, loadOp: y > s.y ? ('load' as const) : ('clear' as const), storeOp: 'store' as const },
          ];
          const pass = encoder.beginRenderPass({ colorAttachments });
          pass.setPipeline(shadowPipeline);
          pass.setBindGroup(0, s.group);
          pass.setScissorRect(s.x, y, size - 2 * s.x, Math.min(SHADE_ROWS, size - s.y - y));
          pass.draw(3);
          pass.end();
          device.queue.submit([encoder.finish()]);
        }
      }
    },
    draw(pass: GPURenderPassEncoder, terrain: GPUBindGroup, viewProj: ArrayLike<number>, eye: Vec3) {
      const treesM = tier.treesM * detail;
      params.halfM = halfM;
      params.treesM = treesM;
      params.hazeM = land.round ? HAZE_M : HAZE_M * 2.5;
      params.treeBase = made.treeBase;
      params.treeScale = made.treeScale;
      params.cut = land.round ? 0 : 1;
      params.cutM = cutM;
      device.queue.writeBuffer(paramsBuffer, 0, params.data);
      const seen = made.seen(Float64Array.from(viewProj), Float64Array.from(eye), detail);
      const { near, nearCounts, far, farCounts, plots } = seen;
      seen.free();
      pass.setBindGroup(0, terrain);
      pass.setBindGroup(1, bind);
      pass.setBindGroup(2, farBind);
      stats.trees = 0;
      stats.triangles = 0;
      for (const [pieces, counts, list, drawn] of [
        [near, nearCounts, nearPieces, nearPipeline],
        [far, farCounts, farPieces, farPipeline],
      ] as const) {
        if (!pieces.length) continue;
        device.queue.writeBuffer(list, 0, pieces as Float32Array<ArrayBuffer>);
        pass.setPipeline(drawn);
        pass.setVertexBuffer(0, list);
        let first = 0;
        counts.forEach((count, k) => {
          if (!count) return;
          pass.setIndexBuffer(indices[k]!.buffer, 'uint16');
          pass.drawIndexed(indices[k]!.count, count, 0, 0, first);
          stats.triangles += (indices[k]!.count / 3) * count;
          first += count;
        });
      }
      pass.setPipeline(treePipeline);
      let using: typeof fineTree | null = null;
      frame++;
      const started = performance.now();
      stats.growing = false;
      for (let k = 0; k < plots.length; k += 3) {
        const [plot, fine, share] = [plots[k]!, plots[k + 1]!, plots[k + 2]!];
        let grown = planted.get(plot);
        if (!grown) {
          if (!land.atOnce && performance.now() - started > PLANT_MS) {
            stats.growing = true;
            continue;
          }
          grown = plantPlot(plot);
        }
        grown.usedAt = frame;
        if (!grown.buffer) continue;
        const tree = fine ? fineTree : plainTree;
        if (tree !== using) {
          using = tree;
          pass.setVertexBuffer(0, tree.buffer);
        }
        const count = Math.ceil(grown.count * share);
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
