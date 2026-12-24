// What every drawing of the land shares: its uniforms and textures (group 0), its heights, and the realistic map's
// sky, tone and detail. Included by terrain.wgsl and alpine.wgsl.

// #include look.wgsl
// #include tone.wgsl

struct TerrainParams {
  viewProj: mat4x4f,
  eye: vec3f,
  spacing: f32, // metres between height points
  sunDir: vec3f, // unit, toward the sun
  fogNear: f32, // where the land starts fading into the sky
  sunColor: vec3f, // white at midday, warmer when the sun is low
  fogFar: f32,
  time: f32, // real seconds, for moving water
  trackStep: f32, // how far apart the groove's slope is measured, in uv
  n: u32, // height points a side
}

// The realistic map's numbers (look.json realistic.tuning, moved by dev/realistic.html on the web), and
// its detail tile's frame (the core's terrain_look.rs detail_texture).
struct RealParams {
  invViewProj: mat4x4f, // the sky: the ray through each pixel
  exposure: f32,
  tonemap: f32, // 0 ACES, 1 AgX
  sunStrength: f32,
  skyStrength: f32,
  wrap: f32, // how far light wraps round the snow, as light scattered under its surface
  aoStrength: f32,
  rockFrom: f32, // steepness (1 - normal.y) where rock starts to show through
  rockTo: f32,
  gullySnow: f32, // how much more snow a hollow keeps, and a ridge loses
  northSnow: f32, // how much more snow north-facing slopes keep
  forest: f32, // how dark the forest makes the ground from afar
  detail: f32, // the noise finer than the grid: rock strata, wind ripples
  haze: f32, // aerial perspective: how quickly distant land fades into the sky
  sparkle: f32,
  pisteAccent: f32, // a thin line of the difficulty colour along a piste's edges
  pisteFill: f32, // the whole piste tinted its difficulty colour: 0 on a day; above 1 deeper
  groomed: f32, // how much brighter and smoother a piste's snow is
  sunDisc: f32,
  detailCells: f32, // the detail tile's coarsest cells across
  detailGain: f32, // its slopes' scale
  detailSide: f32, // its texels a side
}

@group(0) @binding(0) var<uniform> land: TerrainParams;
@group(0) @binding(1) var<uniform> real: RealParams;
@group(0) @binding(2) var heights: texture_2d<f32>;
@group(0) @binding(3) var light: texture_2d<f32>; // sunlight per spot, 1 lit, 0 in a mountain's shadow
@group(0) @binding(4) var tracks: texture_2d<f32>; // r groove, g its outline, a how fast you went
@group(0) @binding(5) var map: texture_2d<f32>; // the pistes' colours, or the street map (alpha: water)
@group(0) @binding(6) var look: texture_2d<f32>; // the core's: openness, hollows, forest
@group(0) @binding(7) var detail: texture_2d<f32>; // the core's repeating detail tile, mipmapped
@group(0) @binding(8) var picked: texture_2d<f32>; // the picked piste, white on black
@group(0) @binding(9) var linearClamp: sampler;
@group(0) @binding(10) var linearRepeatMip: sampler;

fn gridSpacing() -> f32 {
  return land.spacing;
}

fn gridN() -> i32 {
  return i32(land.n);
}

// #include heights.wgsl

// While a way is shown, the other pistes' colour faded by this much (about a third: still seen, to choose
// another way by), and the marked one's glow.
const ROUTE_FADE = 0.35;
const ROUTE_GLOW = 0.6;
const ROUTE_CLEAR = 0.7;

/// The sky seen along `dir`: deep blue overhead, pale at the horizon, warm round a low sun.
fn skyColor(dir: vec3f) -> vec3f {
  let sun = land.sunDir;
  let up = max(dir.y, 0.0);
  let cosSun = max(dot(dir, sun), 0.0);
  let low = 1.0 - smoothstep(0.02, 0.35, sun.y);
  let horizon = mix(REALISTIC_HORIZON, REALISTIC_HORIZON * REALISTIC_DUSK * 1.6, low * pow(cosSun, 3.0) * 0.8);
  let base = mix(horizon, REALISTIC_ZENITH, pow(up, 0.45));
  let sunLin = pow(land.sunColor, vec3f(2.2));
  let glow = sunLin * (pow(cosSun, 8.0) * 0.25 + pow(cosSun, 90.0) * 0.8);
  let disc = sunLin * (smoothstep(0.99975, 0.9999, cosSun) * 30.0 * real.sunDisc);
  return base + (glow + disc) * smoothstep(-0.05, 0.02, dir.y);
}

fn realToScreen(x: vec3f) -> vec4f {
  return vec4f(toneMapped(x * real.exposure, real.tonemap), 1.0);
}

/// The detail tile at a place in its coarsest cells: smooth noise, and its slope per cell.
fn detailAt(cells: vec2f) -> vec3f {
  let t = textureSample(detail, linearRepeatMip, cells / real.detailCells);
  return vec3f(t.x, (t.yz - 0.5) / real.detailGain);
}

fn pisteMaskAt(uv: vec2f) -> f32 {
  let c = textureSampleLevel(map, linearClamp, uv, 0.0).xyz;
  return smoothstep(0.04, 0.15, 1.0 - min(min(c.x, c.y), c.z));
}
