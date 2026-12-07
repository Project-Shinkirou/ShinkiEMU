@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var target_image: texture_storage_2d<rgba8unorm, write>;

fn pixel(p: vec2<i32>) -> vec4<f32> {
    let c = textureLoad(source, clamp(p, vec2<i32>(0), vec2<i32>(textureDimensions(source)) - 1), 0);
    return vec4(c.rgb * c.a, c.a);
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(target_image);
    if any(id.xy >= size) { return; }
    let scale = max(floor(vec2<f32>(size) / vec2<f32>(textureDimensions(source))), vec2(1.0));
    let pos = (vec2<f32>(id.xy) + 0.5) * vec2<f32>(textureDimensions(source)) / vec2<f32>(size) - 0.5;
    let p = vec2<i32>(floor(pos));
    let f = clamp((fract(pos) - 0.5) * scale + 0.5, vec2(0.0), vec2(1.0));
    let c = mix(mix(pixel(p), pixel(p + vec2(1, 0)), f.x),
                mix(pixel(p + vec2(0, 1)), pixel(p + vec2(1, 1)), f.x), f.y);
    textureStore(target_image, vec2<i32>(id.xy), vec4(c.rgb / max(c.a, 1e-8), c.a));
}
