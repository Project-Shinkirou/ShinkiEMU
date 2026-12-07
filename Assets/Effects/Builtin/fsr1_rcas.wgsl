// FidelityFX FSR 1.0, Copyright (c) 2021 Advanced Micro Devices, Inc.
// MIT license. See FSR1-LICENSE.
@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var target_image: texture_storage_2d<rgba8unorm, write>;

fn pixel(p: vec2<i32>) -> vec4<f32> {
    return textureLoad(source, clamp(p, vec2<i32>(0), vec2<i32>(textureDimensions(source)) - 1), 0);
}

override strength: f32 = 0.35;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= textureDimensions(target_image)) { return; }
    let p = vec2<i32>(id.xy);
    let c = pixel(p);
    let a = pixel(p + vec2(-1, 0));
    let b = pixel(p + vec2(1, 0));
    let d = pixel(p + vec2(0, -1));
    let e = pixel(p + vec2(0, 1));
    if any(vec4(a.a, b.a, d.a, e.a) != vec4(c.a)) {
        textureStore(target_image, p, c);
        return;
    }
    let lo = min(min(a.rgb, b.rgb), min(d.rgb, e.rgb));
    let hi = max(max(a.rgb, b.rgb), max(d.rgb, e.rgb));
    let limit = max(-min(lo, c.rgb) / max(4.0 * hi, vec3(1e-8)),
                    -(1.0 - max(hi, c.rgb)) / max(4.0 * (1.0 - lo), vec3(1e-8)));
    let lobe = clamp(max(limit.x, max(limit.y, limit.z)), -0.1875, 0.0) * strength;
    textureStore(target_image, p, vec4((c.rgb + lobe * (a.rgb + b.rgb + d.rgb + e.rgb)) / (1.0 + 4.0 * lobe), c.a));
}
