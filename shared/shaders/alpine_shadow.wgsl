// The alpine map's light map: sunlight per spot of the near or the far square, a ray toward the sun over the near
// land, then the far. Without mountains round it `farHalf` is the near square's, so the far heights are never read.

struct AlpineShadowParams {
  sunDir: vec3f,
  litHalf: f32, // half the side of the square lit
  nearHalf: f32,
  farHalf: f32,
  nearN: f32,
  farN: f32,
  size: f32, // texels a side
  top: f32, // the highest height
  startM: f32, // the ray's first step
  reachM: vec2f, // half the land there is to cast a shadow, east and south
}
@group(0) @binding(0) var<uniform> shadow: AlpineShadowParams;
@group(0) @binding(1) var nearHeights: texture_2d<f32>;
@group(0) @binding(2) var farHeights: texture_2d<f32>;

// #include full_screen.wgsl

fn heightAt(xz: vec2f) -> f32 {
  let near = max(abs(xz.x), abs(xz.y)) < shadow.nearHalf;
  let n = select(shadow.farN, shadow.nearN, near);
  let f = clamp((xz / select(shadow.farHalf, shadow.nearHalf, near) * 0.5 + 0.5) * (n - 1.0), vec2f(0.0), vec2f(n - 1.001));
  let i = vec2i(f);
  let t = fract(f);
  var h: vec4f;
  if (near) {
    h = vec4f(textureLoad(nearHeights, i, 0).x, textureLoad(nearHeights, i + vec2i(1, 0), 0).x, textureLoad(nearHeights, i + vec2i(0, 1), 0).x, textureLoad(nearHeights, i + vec2i(1, 1), 0).x);
  } else {
    h = vec4f(textureLoad(farHeights, i, 0).x, textureLoad(farHeights, i + vec2i(1, 0), 0).x, textureLoad(farHeights, i + vec2i(0, 1), 0).x, textureLoad(farHeights, i + vec2i(1, 1), 0).x);
  }
  return mix(mix(h.x, h.y, t.x), mix(h.z, h.w, t.x), t.y);
}

@fragment
fn shadowFragment(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  let xz = (pos.xy / shadow.size * 2.0 - 1.0) * shadow.litHalf;
  let start = vec3f(xz.x, heightAt(xz) + shadow.startM * 0.3, xz.y);
  let jitter = fract(52.9829189 * fract(dot(floor(pos.xy), vec2f(0.06711056, 0.00583715))));
  var light = 1.0;
  var t = shadow.startM * (0.6 + 0.4 * jitter);
  for (var i = 0; i < 170; i++) {
    let p = start + shadow.sunDir * t;
    if (any(abs(p.xz) > shadow.reachM) || p.y > shadow.top) {
      break;
    }
    light = min(light, 0.5 + 30.0 * (p.y - heightAt(p.xz)) / t);
    if (light <= 0.0) {
      break;
    }
    t = t * 1.04 + shadow.startM * 0.6;
  }
  return vec4f(vec3f(smoothstep(0.0, 1.0, clamp(light, 0.0, 1.0))), 1.0);
}
