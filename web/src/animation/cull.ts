// What of a scene is worth drawing: what the camera sees, in as much detail as its size on the screen needs.
import { MESH_FLOATS, type Mesh } from './models.ts';

type Vec3 = readonly [number, number, number];

/** The planes round what a view-projection matrix (column by column, z 0 to 1) shows: whether a ball is inside them. */
export function frustum(m: ArrayLike<number>) {
  const row = (r: number) => [m[r]!, m[4 + r]!, m[8 + r]!, m[12 + r]!];
  const [x, y, z, w] = [row(0), row(1), row(2), row(3)];
  const plane = (a: number[], sign: number, from = w) => {
    const p = from.map((v, i) => v + sign * a[i]!);
    const l = Math.hypot(p[0]!, p[1]!, p[2]!) || 1;
    return p.map((v) => v / l);
  };
  const planes = [plane(x, 1), plane(x, -1), plane(y, 1), plane(y, -1), plane(z, 1, [0, 0, 0, 0]), plane(z, -1)];
  return (c: Vec3, r: number) => planes.every((p) => p[0]! * c[0] + p[1]! * c[1] + p[2]! * c[2] + p[3]! > -r);
}

/** The camera, for the layers to leave out what it doesn't see. `pxPerM`: CSS pixels a metre takes at one metre's distance. */
/** `plain`: no lift's status is shown, on its stations' roofs or by the balls over them. */
export type Cull = { seen: ReturnType<typeof frustum>; eye: Vec3; pxPerM: number; plain?: boolean };

/** How far a mesh reaches from its origin. */
export function reachOf({ data }: Mesh) {
  let most = 0;
  for (let i = 0; i < data.length; i += MESH_FLOATS) most = Math.max(most, Math.hypot(data[i]!, data[i + 1]!, data[i + 2]!));
  return most;
}

/**
 * A mesh for when it's a few pixels tall: its points moved to a grid `cells` across, and the triangles that leaves
 * with no area dropped, as are those it lays on one another.
 */
export function simpler(mesh: Mesh, cells: number): Mesh {
  const cell = (2 * reachOf(mesh)) / cells;
  const { data } = mesh;
  const out: number[] = [];
  const had = new Set<string>();
  for (let t = 0; t < data.length; t += 3 * MESH_FLOATS) {
    const points = [0, 1, 2].map((k) => {
      const i = t + k * MESH_FLOATS;
      return [data[i]!, data[i + 1]!, data[i + 2]!].map((v) => Math.round(v / cell) * cell).concat(data[i + 3]!);
    });
    const keys = points.map((p) => p.join());
    const key = [...keys].sort().join(' ');
    if (new Set(keys).size < 3 || had.has(key)) continue;
    had.add(key);
    points.forEach((p, k) => {
      const i = t + k * MESH_FLOATS;
      out.push(...p, ...data.subarray(i + 4, i + MESH_FLOATS));
    });
  }
  return { data: Float32Array.from(out), count: out.length / MESH_FLOATS };
}
