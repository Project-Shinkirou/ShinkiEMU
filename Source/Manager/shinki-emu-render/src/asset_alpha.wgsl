@group(0) @binding(0) var original: texture_2d<f32>;
@group(0) @binding(1) var result: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(2) var filtered: texture_2d<f32>;

fn pixel(p: vec2i) -> vec4f {
    return textureLoad(original, clamp(p, vec2i(0), vec2i(textureDimensions(original)) - 1), 0);
}

// Preserve straight RGB wherever coverage exists. Fill holes from the first
// non-empty ring, weighting by coverage to suppress low-alpha color noise.
@compute @workgroup_size(8, 8)
fn expand(@builtin(global_invocation_id) id: vec3u) {
    if any(id.xy >= textureDimensions(result)) { return; }
    let p = vec2i(id.xy);
    let center = pixel(p);
    var rgb = center.rgb;
    if center.a == 0.0 {
        rgb = vec3f(0.0);
        for (var r = 1; r <= 4; r++) {
            var sum = vec4f(0.0);
            for (var y = -r; y <= r; y++) {
                for (var x = -r; x <= r; x++) {
                    if max(abs(x), abs(y)) != r { continue; }
                    let c = pixel(p + vec2i(x, y));
                    sum += vec4f(c.rgb * c.a, c.a);
                }
            }
            if sum.a > 0.0 {
                rgb = sum.rgb / sum.a;
                break;
            }
        }
    }
    textureStore(result, p, vec4f(rgb, 1.0));
}

// Sample the original coverage at output pixel centers. Bilinear interpolation
// stays within the local alpha range even at hard sprite edges.
@compute @workgroup_size(8, 8)
fn merge(@builtin(global_invocation_id) id: vec3u) {
    if any(id.xy >= textureDimensions(result)) { return; }
    let pos = (vec2f(id.xy) + 0.5) * vec2f(textureDimensions(original)) /
              vec2f(textureDimensions(result)) - 0.5;
    let p = vec2i(floor(pos));
    let t = fract(pos);
    let top = mix(pixel(p).a, pixel(p + vec2i(1, 0)).a, t.x);
    let bottom = mix(pixel(p + vec2i(0, 1)).a, pixel(p + vec2i(1, 1)).a, t.x);
    let rgb = textureLoad(filtered, vec2i(id.xy), 0).rgb;
    textureStore(result, vec2i(id.xy), vec4f(rgb, mix(top, bottom, t.y)));
}
