// FidelityFX FSR 1.0, Copyright (c) 2021 Advanced Micro Devices, Inc.
// MIT license. See FSR1-LICENSE.
@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var target_image: texture_storage_2d<rgba8unorm, write>;

fn pixel(p: vec2<i32>) -> vec4<f32> {
    return textureLoad(source, clamp(p, vec2<i32>(0), vec2<i32>(textureDimensions(source)) - 1), 0);
}

fn luma(c: vec3<f32>) -> f32 {
    return dot(c, vec3(0.5, 1.0, 0.5));
}

fn gradient(n: f32, w: f32, c: f32, e: f32, s: f32) -> vec3<f32> {
    let d = vec2(e - w, s - n);
    let range = max(abs(vec2(e, s) - c), abs(c - vec2(w, n)));
    let r = clamp(abs(d) / max(range, vec2(1e-8)), vec2(0.0), vec2(1.0));
    return vec3(d, dot(r, r));
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(target_image);
    if any(id.xy >= size) { return; }
    let pos = (vec2<f32>(id.xy) + 0.5) * vec2<f32>(textureDimensions(source)) / vec2<f32>(size) - 0.5;
    let p = vec2<i32>(floor(pos));
    let f = fract(pos);
    let offsets = array(vec2(0,-1), vec2(1,-1), vec2(-1,0), vec2(0,0), vec2(1,0), vec2(2,0),
                        vec2(-1,1), vec2(0,1), vec2(1,1), vec2(2,1), vec2(0,2), vec2(1,2));
    var taps: array<vec4<f32>, 12>;
    var lum: array<f32, 12>;
    for (var i = 0u; i < 12u; i++) {
        let c = pixel(p + offsets[i]);
        taps[i] = vec4(c.rgb * c.a, c.a);
        lum[i] = luma(taps[i].rgb);
    }
    let g = mix(
        mix(gradient(lum[0], lum[2], lum[3], lum[4], lum[7]), gradient(lum[1], lum[3], lum[4], lum[5], lum[8]), f.x),
        mix(gradient(lum[3], lum[6], lum[7], lum[8], lum[10]), gradient(lum[4], lum[7], lum[8], lum[9], lum[11]), f.x), f.y);
    var direction = vec2(1.0, 0.0);
    if dot(g.xy, g.xy) >= 1.0 / 32768.0 { direction = normalize(g.xy); }
    let edge = g.z * g.z * 0.25;
    let stretch = 1.0 / max(abs(direction.x), abs(direction.y));
    let anisotropy = mix(vec2(1.0), vec2(stretch, 0.5), edge);
    let lobe = mix(0.5, 0.21, edge);
    var sum = vec4(0.0);
    var weight = 0.0;
    for (var i = 0u; i < 12u; i++) {
        let delta = vec2<f32>(offsets[i]) - f;
        let v = vec2(dot(delta, direction), dot(delta, vec2(-direction.y, direction.x))) * anisotropy;
        let d = min(dot(v, v), 1.0 / lobe);
        let base = 0.4 * d - 1.0;
        let window = lobe * d - 1.0;
        let w = (1.5625 * base * base - 0.5625) * window * window;
        sum += taps[i] * w;
        weight += w;
    }
    let lo = min(min(taps[3], taps[4]), min(taps[7], taps[8]));
    let hi = max(max(taps[3], taps[4]), max(taps[7], taps[8]));
    let c = clamp(sum / weight, lo, hi);
    textureStore(target_image, vec2<i32>(id.xy), vec4(c.rgb / max(c.a, 1e-8), c.a));
}
