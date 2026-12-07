@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var target_image: texture_storage_2d<rgba8unorm, write>;
override strength: f32 = 0.35;

fn pixel(p: vec2<i32>) -> vec4<f32> {
    return textureLoad(source, clamp(p, vec2<i32>(0), vec2<i32>(textureDimensions(source)) - 1), 0);
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= textureDimensions(target_image)) { return; }
    let p = vec2<i32>(id.xy);
    let c = pixel(p);
    let threshold = (4.0 + 12.0 * strength) / 255.0;
    var sum = c.rgb;
    var count = 1.0;
    var gradient = false;
    for (var i = 0u; i < 4u; i++) {
        let offsets = array(vec2(3, 0), vec2(0, 3), vec2(2, 2), vec2(-2, 2));
        let a = pixel(p + offsets[i]);
        let b = pixel(p - offsets[i]);
        if a.a == c.a && b.a == c.a && all(abs(a.rgb - c.rgb) <= vec3(threshold))
            && all(abs(b.rgb - c.rgb) <= vec3(threshold)) {
            gradient = gradient || any(a.rgb != c.rgb) || any(b.rgb != c.rgb);
            sum += a.rgb + b.rgb;
            count += 2.0;
        }
    }
    let bayer = array(0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5);
    let ordered = (f32(bayer[(p.y & 3) * 4 + (p.x & 3)]) / 16.0 - 0.46875) / 255.0;
    let adjusted = select(c.rgb, mix(c.rgb, sum / count, strength) + ordered * strength, gradient);
    textureStore(target_image, p, vec4(adjusted, c.a));
}
