// The huts and restaurants along the pistes, out of all the places to eat round a resort (towns.ts, from
// OpenStreetMap): those a skier can stop at, not a village's every restaurant.
import { PROP_SIZE } from './models.ts';
import type { Pine, Vec3 } from './stage.ts';
import type { Eatery } from './towns.ts';

/** On the mountain, this near a piste or a lift's station; in a village, right by the piste. */
const NEAR_M = 200;
const NEAR_IN_VILLAGE_M = 50;
const HUT_SIZE = 1.25;

function toSegment(x: number, z: number, a: Vec3, b: Vec3) {
  const [dx, dz] = [b[0] - a[0], b[2] - a[2]];
  const t = Math.max(0, Math.min(1, ((x - a[0]) * dx + (z - a[2]) * dz) / (dx * dx + dz * dz || 1)));
  return Math.hypot(x - a[0] - dx * t, z - a[2] - dz * t);
}

/** Those near one of the `lines` (the pistes' and their areas' edges) or `stations`. */
export function alongPistes(eateries: Eatery[], lines: readonly (readonly Vec3[])[], stations: readonly Vec3[]): Eatery[] {
  return eateries.filter(({ at: [x, , z], inVillage }) => {
    const near = inVillage ? NEAR_IN_VILLAGE_M : NEAR_M;
    if (!inVillage && stations.some((s) => Math.hypot(s[0] - x, s[2] - z) < near)) return true;
    return lines.some((line) => line.some((p, k) => k > 0 && toSegment(x, z, line[k - 1]!, p) < near));
  });
}

/** The house of each that's out of the villages (theirs have theirs), its front down the slope. */
export function hutHouses(eateries: Eatery[], heightAt: (x: number, z: number) => number): Pine[] {
  return eateries
    .filter((e) => !e.inVillage)
    .map(({ at: [x, y, z] }) => {
      const down = [heightAt(x - 15, z) - heightAt(x + 15, z), heightAt(x, z - 15) - heightAt(x, z + 15)] as const;
      // Its front is the model's z, which the engine turns to (sin yaw, cos yaw).
      return { foot: [x, y, z], size: HUT_SIZE * PROP_SIZE, house: true, shade: 0.5, yaw: Math.atan2(down[0], down[1]) };
    });
}
