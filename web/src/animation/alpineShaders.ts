// The alpine map's shaders with the mountains round it, which only the web draws: the shared ones
// (shared/shaders/alpine.wgsl), and the far land to the horizon.
import { ALPINE_WGSL } from './generated/shaders.ts';

export const ALPINE_ROUND_WGSL = /* wgsl */ `${ALPINE_WGSL}

struct Far {
  halfM: f32,
  n: f32,
}

@group(2) @binding(0) var<uniform> far: Far;
@group(2) @binding(1) var farHeights: texture_2d<f32>;
@group(2) @binding(2) var farNormals: texture_2d<f32>;
@group(2) @binding(3) var farCover: texture_2d<f32>;
@group(2) @binding(4) var farLight: texture_2d<f32>;

@vertex
fn farVertex(@builtin(vertex_index) v: u32, @location(0) piece: vec4f) -> AlpineOut {
  let n = i32(far.n);
  let cell = cellOf(v, piece.xy, n);
  let drop = select(0.0, piece.z, v >= SIDE * SIDE);
  let xz = (vec2f(cell) / (far.n - 1.0) * 2.0 - 1.0) * far.halfM;
  var out: AlpineOut;
  out.world = vec3f(xz.x, textureLoad(farHeights, cell, 0).x - drop, xz.y);
  out.pos = land.viewProj * vec4f(out.world, 1.0);
  return out;
}

@fragment
fn farFragment(in: AlpineOut) -> @location(0) vec4f {
  let world = in.world;
  let n = unpacked(textureSample(farNormals, smoothClamp, onSquare(world.xz, far.halfM, textureDimensions(farNormals))).xy);
  let here = textureSample(farCover, smoothClamp, onSquare(world.xz, far.halfM, textureDimensions(farCover)));
  let sunlight = textureSample(farLight, linearClamp, world.xz / (2.0 * far.halfM) + 0.5).x;
  let mid = detailAt(world.xz / 60.0).x;
  let big = detailAt(world.xz / 260.0 + vec2f(11.0, 5.0)).x;
  let metresPerPx = fwidth(world.x) + fwidth(world.z);
  if (max(abs(world.x), abs(world.z)) < alpine.halfM - 4.0) {
    discard;
  }
  let wood = smoothstep(0.25, 0.65, here.x + (mid - 0.5) * 0.5);
  // The far grid is coarse, so its slopes are gentler than they are.
  let steep = 1.0 - n.y;
  let rock = rockiness(steep * 1.35, here.y, wood, (mid - 0.5) * 0.2 + (big - 0.5) * 0.14);
  var surface: Surface;
  surface.albedo = mix(REALISTIC_SNOW, mix(REALISTIC_ROCK, REALISTIC_ROCK_PALE, big), rock);
  surface.normal = n;
  surface.rough = rock;
  let painted = canopy(world, n, metresPerPx, big);
  surface.albedo = mix(surface.albedo, painted.albedo, wood);
  surface.normal = normalize(mix(surface.normal, painted.normal, wood));
  surface.rough = max(surface.rough, wood);
  return realToScreen(throughAir(lit(surface, sunlight, 1.0), world, 0.0));
}
`;
