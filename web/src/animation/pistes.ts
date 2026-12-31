// The resort's pistes as one picture over the terrain square, for the snow to be tinted with: white
// where there is none, each piste in its sign's colour, pale (LOOK.pistes). Easier pistes go first, so
// where pistes overlap the harder one shows, as it does on a piste map.

import type { DayMeta, Piste, PisteColour } from '../animation-api';
import * as core from '../core/wasm/core.js';
import { LOOK } from './look.ts';

const ORDER: PisteColour[] = ['green', 'blue', 'red', 'orange', 'black', 'park'];

/**
 * What goes on the picture under the pistes, in the same units: the villages' patches, and over them the
 * roads that matter, the smaller first (towns.ts), as the apps paint them (trailrider-ffi scene.rs).
 */
export type UnderPistes = { villages: [number, number][][]; roads: { widthM: number; line: [number, number][] }[] };

/** A village's patch: pale cream, which the land's shader washes the snow with only partly, so it stays light. */
const VILLAGE_FILL = '#f6f0e6';
/** A road: cleared tarmac, and its edge. */
const ROAD_FILL = '#736f69';
const ROAD_EDGE = '#4e4b47';

/** A shape of the core's (piste_paint.rs), in the picture's pixels: `points` x, y after each other, colours 0xAARRGGBB;
 * an area's `holes`, as `points` each, aren't filled. */
type PisteShape = { points: number[]; holes?: number[][]; area: boolean; fill: number; edge: number; edgeWidth: number; fillWidth: number };

/** Paths on `ctx`, their points put on it by `at`: a line's or ring's, and an area's, its outer ring then its holes (to fill 'evenodd'). */
function pathsOn(ctx: OffscreenCanvasRenderingContext2D, at: (p: [number, number]) => [number, number]) {
  const add = (points: [number, number][], close: boolean) => {
    points.forEach((p, k) => {
      if (k) ctx.lineTo(...at(p));
      else ctx.moveTo(...at(p));
    });
    if (close) ctx.closePath();
  };
  return {
    path: (points: [number, number][], close: boolean) => {
      ctx.beginPath();
      add(points, close);
    },
    areaPath: (rings: [number, number][][]) => {
      ctx.beginPath();
      for (const ring of rings) add(ring, true);
    },
  };
}

/** A picture `size` pixels a side over the square of half-width `half` round (cx, cy), white, and its paths. */
function picture(cx: number, cy: number, half: number, size: number) {
  const canvas = new OffscreenCanvas(size, size);
  const ctx = canvas.getContext('2d', { willReadFrequently: true })!;
  ctx.fillStyle = '#ffffff';
  ctx.fillRect(0, 0, size, size);
  ctx.lineJoin = ctx.lineCap = 'round';
  const px = size / (2 * half); // pixels per unit
  const at = ([x, y]: [number, number]): [number, number] => [(x - cx + half) * px, (y - cy + half) * px];
  return { ctx, px, ...pathsOn(ctx, at) };
}

/**
 * The pistes of a day's `meta` over the square of half-width `half` (in the samples' units) around (cx, cy),
 * `size` pixels wide, north up, as the street map is. `groundScale` turns those units into metres on
 * the ground. Null when there are none.
 */
export function paintPistes(meta: DayMeta, cx: number, cy: number, half: number, groundScale: number, size: number) {
  const pistes = meta.pistes ?? [];
  if (!pistes.length) return null;
  const { ctx, px, path, areaPath } = picture(cx, cy, half, size);
  const width = (LOOK.pistes.widthM / groundScale) * px;
  const byColour = (piste: Piste) => ORDER.indexOf(piste.colour);
  for (const piste of [...pistes].sort((a, b) => byColour(a) - byColour(b))) {
    const fill = LOOK.pistes[piste.colour];
    // A stretch shared with a harder piste has that one's colour for its edges, so it carries on.
    const edge = piste.also ? darker(LOOK.pistes[piste.also], LOOK.pistes.sharedEdge) : darker(fill, LOOK.pistes.edge);
    const band = piste.also ? 1.3 : 1;
    if (piste.areas) {
      areaPath(piste.areas);
      ctx.fillStyle = fill;
      ctx.fill('evenodd');
      ctx.strokeStyle = edge;
      ctx.lineWidth = Math.max(1, width * (piste.also ? 0.25 : 0.08));
      ctx.stroke();
    } else if (piste.line) {
      // A darker band under a narrower fill: the piste with its edges.
      path(piste.line, false);
      ctx.strokeStyle = edge;
      ctx.lineWidth = Math.max(2, width * band);
      ctx.stroke();
      ctx.strokeStyle = fill;
      ctx.lineWidth = Math.max(1, width * 0.84 * (piste.also ? 0.85 : 1));
      ctx.stroke();
    }
  }
  return { image: ctx.getImageData(0, 0, size, size) };
}

/**
 * A resort's pistes and snow parks on its own map, over the square paintPistes takes, as the core shapes them
 * (piste_paint.rs, the phones' too): in their status, bending, with chevrons the way they go. `under`: the villages and
 * roads round it, painted first. `wide`: the lines this many times as wide as they are, for land so big they would be
 * lost on it. Null when there's nothing. It yields where it can stop on the way (shares.ts).
 */
export function* paintingResortPistes(
  pistes: Piste[],
  cx: number,
  cy: number,
  half: number,
  groundScale: number,
  size: number,
  under?: UnderPistes,
  wide = 1,
) {
  if (!pistes.length && !under?.villages.length && !under?.roads.length) return null;
  const { ctx, px, path } = picture(cx, cy, half, size);
  for (const ring of under?.villages ?? []) {
    path(ring, true);
    ctx.fillStyle = ctx.strokeStyle = VILLAGE_FILL;
    ctx.lineWidth = 1;
    ctx.fill();
    ctx.stroke();
  }
  for (const road of under?.roads ?? []) {
    const w = (road.widthM / groundScale) * px;
    path(road.line, false);
    ctx.strokeStyle = ROAD_EDGE;
    ctx.lineWidth = Math.max(2, w * 1.3);
    ctx.stroke();
    ctx.strokeStyle = ROAD_FILL;
    ctx.lineWidth = Math.max(1.5, w);
    ctx.stroke();
  }
  yield;
  const shapes = JSON.parse(core.resortPisteShapes(JSON.stringify(pistes), cx, cy, half, groundScale, size, wide)) as PisteShape[];
  const css = (argb: number) => `#${(argb & 0xffffff).toString(16).padStart(6, '0')}`;
  for (const { points, holes = [], area, fill, edge, edgeWidth, fillWidth } of shapes) {
    yield;
    ctx.beginPath();
    for (const p of [points, ...holes]) {
      ctx.moveTo(p[0]!, p[1]!);
      for (let k = 2; k < p.length; k += 2) ctx.lineTo(p[k]!, p[k + 1]!);
      if (area) ctx.closePath();
    }
    if (area) {
      ctx.fillStyle = css(fill);
      ctx.fill('evenodd');
    }
    ctx.strokeStyle = css(edge);
    ctx.lineWidth = edgeWidth;
    ctx.stroke();
    if (!area && (fill !== edge || fillWidth !== edgeWidth)) {
      ctx.strokeStyle = css(fill);
      ctx.lineWidth = fillWidth;
      ctx.stroke();
    }
  }
  yield;
  return { image: ctx.getImageData(0, 0, size, size) };
}

/**
 * The pistes' mask (a picked piste's pieces), white on black, `size` pixels a side over the same square as paintPistes's picture
 * (the terrain's): its areas filled, its line a little wider than painted, so the picture's own edges
 * bound it where the terrain draws it in full colour (terrainLayer's setPicked).
 */
export function paintPicked(picked: Piste[], cx: number, cy: number, half: number, groundScale: number, size: number) {
  const canvas = new OffscreenCanvas(size, size);
  const ctx = canvas.getContext('2d', { willReadFrequently: true })!;
  ctx.fillStyle = '#000000';
  ctx.fillRect(0, 0, size, size);
  const px = size / (2 * half);
  const at = ([x, y]: [number, number]): [number, number] => [(x - cx + half) * px, (y - cy + half) * px];
  const { path, areaPath } = pathsOn(ctx, at);
  ctx.fillStyle = ctx.strokeStyle = '#ffffff';
  ctx.lineJoin = ctx.lineCap = 'round';
  const width = (LOOK.pistes.widthM / groundScale) * px;
  for (const piste of picked) {
    if (piste.areas) {
      areaPath(piste.areas);
      ctx.fill('evenodd');
      ctx.lineWidth = Math.max(2, width * 0.3);
      ctx.stroke();
    }
    if (piste.line) {
      path(piste.line, false);
      ctx.lineWidth = Math.max(3, width * 1.6);
      ctx.stroke();
    }
  }
  return ctx.getImageData(0, 0, size, size);
}

function darker(hex: string, by: number) {
  const channel = (i: number) =>
    Math.round(parseInt(hex.slice(i, i + 2), 16) * by)
      .toString(16)
      .padStart(2, '0');
  return `#${channel(1)}${channel(3)}${channel(5)}`;
}
