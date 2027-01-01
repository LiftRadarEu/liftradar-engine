// The alpine map (docs/alpine-plan.md): a resort's real land, drawn in pieces, each in the detail its distance needs,
// and its forest, a tree at a time close by and painted on the land past that. Group 0 is terrain.wgsl's own.

// #include land.wgsl

struct AlpineParams {
  halfM: f32, // half the land's side
  treesM: f32, // trees stand up to here
  hazeM: f32,
  treeBase: f32, // the height the trees' y are over
  treeScale: f32, // how many times larger than life the trees are: over a ski day, beside its rider; 1 over a resort
  cut: f32, // 1 for the resort's land alone, melting into the sky at its edges; 0 with the mountains round it
  cutM: vec2f, // half of that land, east and south: the whole square, or a rectangle for an elongated resort
}

@group(1) @binding(0) var<uniform> alpine: AlpineParams;
@group(1) @binding(1) var normals: texture_2d<f32>;
@group(1) @binding(2) var cover: texture_2d<f32>; // r forest, g bare ground, b ice, a water
@group(1) @binding(3) var smoothClamp: sampler; // through the mip levels

const SIDE = 65u; // a piece's points a side: the core's alpine::view::CHUNK cells and one
// The land melts into the sky over its last so many metres at most: less than pack.py leaves round a resort (MARGIN_M), so its
// outermost lifts stand on clear land however wide it is.
const MELT_M = 700.0;
const PISTE_WASH = 0.9; // a little paler than on the plain map: the land has more to show

struct AlpineOut {
  @builtin(position) pos: vec4f,
  @location(0) world: vec3f,
}

// A piece's points are numbered row by row, then again for its skirt: the same points let down, which hides the
// gaps where pieces of different detail meet. It shortens to nothing where the land melts into the sky, under whose edge
// it would hang in sight.
fn cellOf(v: u32, first: vec2f, n: i32) -> vec2i {
  let k = i32(v % (SIDE * SIDE));
  return clamp(vec2i(first) + vec2i(k % i32(SIDE), k / i32(SIDE)), vec2i(0), vec2i(n - 1));
}

@vertex
fn nearVertex(@builtin(vertex_index) v: u32, @location(0) piece: vec4f) -> AlpineOut {
  let cell = cellOf(v, piece.xy, gridN());
  let at = vec2f(cell) * land.spacing - halfSize();
  let drop = select(0.0, piece.z * (1.0 - rimOf(at)), v >= SIDE * SIDE);
  var out: AlpineOut;
  out.world = vec3f(at.x, heightAtCell(cell.x, cell.y) - drop, at.y);
  out.pos = land.viewProj * vec4f(out.world, 1.0);
  return out;
}

/// Where a point of a square's picture is, whose first and last texels lie on its edges.
fn onSquare(xz: vec2f, half: f32, texels: vec2u) -> vec2f {
  let n = vec2f(texels);
  return ((xz / half * 0.5 + 0.5) * (n - 1.0) + 0.5) / n;
}

fn unpacked(slope: vec2f) -> vec3f {
  return normalize(vec3f(slope.x, sqrt(max(1.0 - dot(slope, slope), 0.01)), slope.y));
}

/// How far into the sky the edge of the land cut out is, as terrain.wgsl's own: 0 the land, 1 nothing left of it.
fn rimOf(xz: vec2f) -> f32 {
  let inside = alpine.cutM - abs(xz);
  let across = min(2.0 * min(alpine.cutM.x, alpine.cutM.y), MELT_M / SHADING_EDGE_HAZE);
  let edge = min(inside.x, inside.y) / across;
  return alpine.cut * (1.0 - smoothstep(0.01, SHADING_EDGE_HAZE, edge));
}

/// The air between the camera and the land: thicker down in the valleys, blue against the sky.
fn throughAir(rgb: vec3f, world: vec3f, clear: f32) -> vec3f {
  let rim = rimOf(world.xz);
  let toLand = world - land.eye;
  let far = length(toLand);
  let height = max((world.y + land.eye.y) * 0.5, 0.0);
  let air = 1.0 - exp(-far / alpine.hazeM * real.haze * exp(-max(height - 1200.0, 0.0) / 7000.0));
  let behind = skyColor(normalize(vec3f(toLand.x, max(toLand.y, 0.02 * far * (1.0 - rim)), toLand.z)));
  return mix(mix(rgb, behind * 0.95, air * (1.0 - clear)), behind, rim);
}

/// The light map, evened out over its texels: each one's shadow ray starts a little further than the next's, which shows as
/// a comb along a shadow's edge.
fn sunlightAt(uv: vec2f) -> f32 {
  let s = 0.8 / vec2f(textureDimensions(light));
  let a = textureSample(light, linearClamp, uv + vec2f(s.x, s.y * 0.4)).x + textureSample(light, linearClamp, uv - vec2f(s.x, s.y * 0.4)).x;
  let b = textureSample(light, linearClamp, uv + vec2f(-s.x * 0.4, s.y)).x + textureSample(light, linearClamp, uv - vec2f(-s.x * 0.4, s.y)).x;
  return (a + b) * 0.25;
}

struct Surface {
  albedo: vec3f,
  normal: vec3f,
  rough: f32, // 0 snow, whose light wraps round it, 1 rock and forest
}

/// The forest as seen from above and afar: crowns catching the sun, dark between them, snow on some.
fn canopy(world: vec3f, n: vec3f, metresPerPx: f32, blot: f32) -> Surface {
  // Two sizes of crown at angles to each other, so no rows show; each fades out before it's too small to see.
  let p = vec2f(world.x * 0.83 + world.z * 0.55, world.z * 0.83 - world.x * 0.55) / (5.2 * alpine.treeScale);
  let fine = detailAt(p).xyz;
  let clump = detailAt(world.xz / (17.0 * alpine.treeScale) + vec2f(5.0, 29.0)).xyz;
  let grain = metresPerPx / alpine.treeScale;
  let seen = 1.0 - smoothstep(1.2, 4.0, grain);
  let seenClump = 1.0 - smoothstep(5.0, 16.0, grain);
  let crown = smoothstep(0.3, 0.7, fine.x);
  // Stands of older and younger trees, seen from however far.
  let stand = smoothstep(0.25, 0.75, detailAt(world.xz / 130.0 + vec2f(41.0, 7.0)).x);
  let shade = mix(0.75, mix(0.35, 1.15, crown), seen) * mix(1.0, 0.6 + 0.8 * clump.x, seenClump) * mix(0.72, 1.2, stand);
  let snowy = 0.07 + 0.1 * smoothstep(0.35, 0.8, blot) + 0.1 * (crown - 0.5) * seen;
  var out: Surface;
  out.albedo = mix(vec3f(0.024, 0.043, 0.022), vec3f(0.6, 0.58, 0.55), snowy) * shade;
  let tilt = fine.yz * 0.55 * seen + clump.yz * 0.35 * seenClump;
  out.normal = normalize(n - vec3f(tilt.x, 0.0, tilt.y));
  out.rough = 1.0;
  return out;
}

fn lit(s: Surface, sunlight: f32, open: f32) -> vec3f {
  let sun = land.sunDir;
  let sunLin = pow(land.sunColor, vec3f(2.2)) * real.sunStrength;
  let ndl = dot(s.normal, sun);
  let diffuse = mix(clamp((ndl + real.wrap) / (1.0 + real.wrap), 0.0, 1.0), max(ndl, 0.0), s.rough);
  let daylight = 0.35 + 0.65 * smoothstep(-0.05, 0.4, sun.y);
  let sky = REALISTIC_SKY_AMBIENT * (real.skyStrength * 1.25 * daylight * (0.55 + 0.45 * s.normal.y) * open);
  // What the sunlit snow round about throws back, warm.
  let bounce = sunLin * 0.05 * open * smoothstep(0.0, 0.3, sun.y);
  return s.albedo * (sunLin * (diffuse * sunlight) + sky + bounce);
}

/// Rock shows where it's steep; where the map has bare ground, on gentler slopes too.
fn rockiness(steep: f32, bare: f32, forest: f32, ragged: f32) -> f32 {
  let shift = ragged + mix(0.1, -0.13, bare);
  return smoothstep(real.rockFrom + shift, real.rockTo + shift, steep) * (1.0 - forest * 0.8);
}

@fragment
fn nearFragment(in: AlpineOut) -> @location(0) vec4f {
  let world = in.world;
  let uv = onSquare(world.xz, alpine.halfM, textureDimensions(heights));
  let n = unpacked(textureSample(normals, smoothClamp, onSquare(world.xz, alpine.halfM, textureDimensions(normals))).xy);
  let here = textureSample(cover, smoothClamp, onSquare(world.xz, alpine.halfM, textureDimensions(cover)));
  let mapUv = world.xz / (2.0 * alpine.halfM) + 0.5;
  let sunlight = sunlightAt(mapUv);
  let lk = textureSample(look, linearClamp, uv);
  let metresPerPx = fwidth(world.x) + fwidth(world.z);
  let fbm = detailAt(world.xz / 7.0).x;
  let mid = detailAt(world.xz / 23.0 + vec2f(3.0, 17.0)).x;
  let big = detailAt(world.xz / 90.0 + vec2f(11.0, 5.0)).x;
  let away = length(world - land.eye);

  // The pistes, as terrain.wgsl's realSnowFragment has them: a wash of their colour, a line along their edges, and
  // what's picked in its colour in full.
  let pisteColor = textureSample(map, linearClamp, mapUv).xyz;
  let piste = smoothstep(0.04, 0.15, 1.0 - min(min(pisteColor.x, pisteColor.y), pisteColor.z));
  let reach = (metresPerPx * 0.75) / (2.0 * alpine.halfM);
  let outside = min(
    min(pisteMaskAt(mapUv + vec2f(reach, 0.0)), pisteMaskAt(mapUv - vec2f(reach, 0.0))),
    min(pisteMaskAt(mapUv + vec2f(0.0, reach)), pisteMaskAt(mapUv - vec2f(0.0, reach))),
  );
  let mark = textureSample(picked, linearClamp, mapUv).xy;
  let full = mark.x * max(piste, smoothstep(1.0, 6.0, metresPerPx));
  let faded = mark.y * (1.0 - mark.x) * ROUTE_FADE;
  let line = piste * (1.0 - outside) * real.pisteAccent * 0.8 * (1.0 - faded);
  let pale = vec3f(1.0) - pisteColor;
  let hue = vec3f(1.0) - pale / max(max(max(pale.x, pale.y), pale.z), 0.0001) * 0.3;
  let accent = pow(hue, vec3f(8.8));
  let paler = mix(vec3f(1.0), pow(hue, vec3f(1.5 * 2.2 * max(real.pisteFill, 1.0))), piste * min(real.pisteFill, 1.0) * PISTE_WASH);
  let wash = mix(mix(paler, vec3f(1.0), faded), accent, full);

  let steep = 1.0 - n.y;
  let north = (-n.z / max(length(n.xz), 0.001)) * smoothstep(0.03, 0.15, steep);
  let hollow = (lk.y - 0.5) * 0.6 + (lk.z - 0.5) * 0.4;
  let ragged = clamp(hollow * real.gullySnow * 0.3 + north * real.northSnow * 0.08 + ((fbm - 0.5) * 0.14 + (mid - 0.5) * 0.12 + (big - 0.5) * 0.1) * real.detail, -0.16, 0.2);
  let wood = smoothstep(0.3, 0.55, here.x + (mid - 0.5) * 0.5) * (1.0 - piste);
  let rock = rockiness(steep, here.y, wood, ragged) * (1.0 - piste * 0.8);

  // Snow, with wind ripples close up; a glacier's steeps bluer.
  let q = mix(vec2f(world.x / 1.2, world.z / 6.0), world.xz / 3.0, rock) / real.detailCells;
  let qx = dpdx(q);
  let qy = dpdy(q);
  let near = 1.0 - smoothstep(1.5, 6.0, metresPerPx);
  let grain = real.detail * near * mix(0.07 * (1.0 - piste), 0.9, rock);
  let coarse = detailAt(world.xz / 14.0).yz * rock * 0.5 * (1.0 - smoothstep(6.0, 20.0, metresPerPx));
  let slope = (textureSampleGrad(detail, linearRepeatMip, q, qx, qy).yz - 0.5) / real.detailGain * 0.8 * grain + coarse;
  let sq = vec2f(world.y / 2.5 + fbm * 3.0, world.x / 300.0) / real.detailCells;
  let strata = textureSampleGrad(detail, linearRepeatMip, sq, dpdx(sq), dpdy(sq)).x;
  let stone = mix(REALISTIC_ROCK, REALISTIC_ROCK_PALE, clamp(strata * fbm * 1.2 + (big - 0.5) * 0.8, 0.0, 1.0));
  let blue = mix(vec3f(1.0), vec3f(0.72, 0.88, 1.0), here.z * smoothstep(0.12, 0.35, steep));
  let snow = REALISTIC_SNOW * blue * (1.0 + piste * 0.04 - (1.0 - piste) * (fbm - 0.5) * 0.06);
  var surface: Surface;
  surface.albedo = mix(mix(snow * wash, accent, line), stone, rock);
  // Your tracks: a groove whose walls bend the ground's normal, its floor packed.
  let track = textureSample(tracks, linearClamp, mapUv);
  var across = vec2f(0.0);
  if (track.y > 0.0) {
    across = grooveAcross(mapUv) * smoothstep(0.0, 0.5, track.y);
  }
  surface.albedo = surface.albedo * mix(1.0, 0.86, smoothstep(SHADING_GROOVE_FLOOR_FROM, SHADING_GROOVE_FLOOR_TO, track.x) * (1.0 - rock));
  surface.normal = normalize(n + vec3f(slope.x, 0.0, slope.y) + vec3f(across.x, 0.0, across.y) * SHADING_GROOVE_STEEP);
  surface.rough = rock;

  // Under the trees that stand, their shade; past them the forest painted.
  let painted = canopy(world, n, metresPerPx, big);
  let paint = wood * smoothstep(0.45, 0.92, away / alpine.treesM);
  // From far enough for a tree to be a few pixels, what's between them is their undersides, not the snow.
  let between = wood * smoothstep(0.35, 2.5, metresPerPx / alpine.treeScale) * 0.75;
  surface.albedo = mix(surface.albedo * (1.0 - wood * 0.6), painted.albedo, max(paint, between));
  surface.normal = normalize(mix(surface.normal, painted.normal, paint));
  surface.rough = max(surface.rough, paint);

  let open = clamp(1.0 - (1.0 - lk.x) * 1.8 * real.aoStrength, 0.1, 1.0);
  var rgb = lit(surface, sunlight, open);
  rgb = rgb + accent * full * (1.0 - rock) * (1.0 - paint) * ROUTE_GLOW;
  // Gone altogether, it mustn't hide what's behind it.
  if (rimOf(world.xz) >= 1.0) {
    discard;
  }
  return realToScreen(throughAir(rgb, world, full * ROUTE_CLEAR));
}

// ---------- The forest ----------

struct TreeOut {
  @builtin(position) pos: vec4f,
  @location(0) world: vec3f,
  @location(1) normal: vec3f,
  @location(2) up: f32, // how far up the tree, 0 to 1
  @location(3) @interpolate(flat) seed: f32,
  @location(4) @interpolate(flat) sunlight: f32,
}

@vertex
fn treeVertex(@location(0) at: vec3f, @location(1) outward: vec2f, @location(2) tree: vec4u) -> TreeOut {
  let seed = f32(tree.w & 255u) / 255.0;
  let foot = vec3f(
    (f32(tree.x) / 65535.0 * 2.0 - 1.0) * alpine.halfM,
    f32(tree.z) * 0.1 + alpine.treeBase,
    (f32(tree.y) / 65535.0 * 2.0 - 1.0) * alpine.halfM,
  );
  // The furthest shrink away into the painted forest, each at its own distance.
  let far = length(foot - land.eye) / alpine.treesM;
  let tall = f32(tree.w >> 8u) * 0.15 * alpine.treeScale * (1.0 - rimOf(foot.xz)) * (1.0 - smoothstep(0.5 + seed * 0.38, 0.62 + seed * 0.38, far));
  let c = cos(seed * 40.0);
  let s = sin(seed * 40.0);
  let turned = vec3f(at.x * c - at.z * s, at.y, at.x * s + at.z * c);
  var out: TreeOut;
  out.world = foot + (turned * vec3f(0.85 + seed * 0.4, 1.0, 0.85 + seed * 0.4) - vec3f(0.0, 0.04, 0.0)) * tall;
  out.pos = land.viewProj * vec4f(out.world, 1.0);
  out.normal = vec3f(outward.x * c - outward.y * s, 0.42, outward.x * s + outward.y * c);
  out.up = at.y;
  out.seed = seed;
  out.sunlight = textureSampleLevel(light, linearClamp, foot.xz / (2.0 * alpine.halfM) + 0.5, 0.0).x;
  return out;
}

@fragment
fn treeFragment(in: TreeOut) -> @location(0) vec4f {
  var s: Surface;
  let needles = mix(vec3f(0.017, 0.038, 0.02), vec3f(0.045, 0.058, 0.024), in.seed);
  // Snow lies in patches on the boughs, more on some trees.
  let patches = detailAt(in.world.xz / 1.3 + vec2f(in.world.y * 0.9, in.seed * 60.0)).x;
  let snowy = smoothstep(0.52, 0.72, patches + (in.seed - 0.5) * 0.25) * 0.55;
  s.albedo = mix(needles, REALISTIC_SNOW * 0.8, snowy);
  s.normal = normalize(in.normal);
  s.rough = 0.6;
  // Its foot in its neighbours' shade.
  let open = mix(0.3, 1.0, smoothstep(0.0, 0.75, in.up));
  return realToScreen(throughAir(lit(s, in.sunlight * open, open), in.world, 0.0));
}
