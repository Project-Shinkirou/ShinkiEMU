override radius: i32 = 8;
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
        for (var r = 1; r <= radius; r++) {
            var sum = vec4f(0.0);
            // Walk the perimeter once. Each corner belongs to one side.
            for (var t = -r; t < r; t++) {
                let a = pixel(p + vec2i(t, -r));
                let b = pixel(p + vec2i(r, t));
                let c = pixel(p + vec2i(-t, r));
                let d = pixel(p + vec2i(-r, -t));
                sum += vec4f(a.rgb * a.a + b.rgb * b.a + c.rgb * c.a + d.rgb * d.a,
                             a.a + b.a + c.a + d.a);
            }
            if sum.a > 0.0 {
                rgb = sum.rgb / sum.a;
                break;
            }
        }
    }
    textureStore(result, p, vec4f(rgb, 1.0));
}

// Sample the original coverage at output pixel centers. Soft edges retain bilinear weights.
@compute @workgroup_size(8, 8)
fn merge(@builtin(global_invocation_id) id: vec3u) {
    if any(id.xy >= textureDimensions(result)) { return; }
    let pos = (vec2f(id.xy) + 0.5) * vec2f(textureDimensions(original)) /
              vec2f(textureDimensions(result)) - 0.5;
    // Symmetric pair weights preserve total coverage at integer scales:
    // each transfer from c to n is balanced by the reverse transfer.
    let c = vec2i(floor(pos + 0.5));
    let step = vec2i(sign(pos - vec2f(c)));
    let blend = abs(pos - vec2f(c));
    let center = pixel(c).a;
    var coverage = center;
    for (var y = 0; y <= 1; y++) {
        for (var x = 0; x <= 1; x++) {
            let offset = clamp(c + vec2i(x,y) * step, vec2i(0), vec2i(textureDimensions(original))-1) - c;
            let other = pixel(c + offset).a;
            if other == center { continue; }
            let weight = select(1.0-blend.x,blend.x,x==1) * select(1.0-blend.y,blend.y,y==1);
            var transfer = 1.0;
            if abs(other - center) == 1.0 {
                let tangent = vec2i(-offset.y,offset.x);
                let parallel = abs(pixel(c+tangent).a - pixel(c+offset+tangent).a)
                    + abs(pixel(c-tangent).a - pixel(c+offset-tangent).a);
                transfer = 1.0 - 0.22 * parallel;
            }
            coverage += (other-center) * weight * transfer;
        }
    }
    let rgb = textureLoad(filtered, vec2i(id.xy), 0).rgb;
    textureStore(result, vec2i(id.xy), vec4f(rgb, coverage));
}
