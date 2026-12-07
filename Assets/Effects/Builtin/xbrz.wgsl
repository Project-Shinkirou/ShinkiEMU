// WGSL implementation of Zenju's xBRZ algorithm (https://sourceforge.net/projects/xbrz/).
// Corner classification uses a 5x5 stencil, evaluated in four rotations.
@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var target_image: texture_storage_2d<rgba8unorm, write>;
override scale: u32 = 2u;

fn pixel(p: vec2<i32>) -> vec4<f32> {
    return textureLoad(source, clamp(p, vec2<i32>(0), vec2<i32>(textureDimensions(source)) - 1), 0);
}

fn distance_ycbcr(a: vec4<f32>, b: vec4<f32>) -> f32 {
    let rgb = a.rgb - b.rgb;
    let y = dot(rgb, vec3(0.2627, 0.6780, 0.0593));
    let cb = (rgb.b - y) * 0.531519;
    let cr = (rgb.r - y) * 0.678150;
    return min(a.a, b.a) * length(vec3(y, cb, cr)) + abs(a.a - b.a);
}

fn similar(a: vec4<f32>, b: vec4<f32>) -> bool {
    return distance_ycbcr(a, b) < 30.0 / 255.0;
}

fn corner(p: vec2<i32>, x: vec2<i32>, y: vec2<i32>, center: vec4<f32>) -> u32 {
    let east = pixel(p + x);
    let south = pixel(p + y);
    let diagonal = pixel(p + x + y);
    if (all(center == east) && all(south == diagonal)) ||
       (all(center == south) && all(east == diagonal)) { return 0u; }
    let across = 4.0 * distance_ycbcr(east, south)
        + distance_ycbcr(pixel(p - x + y), center)
        + distance_ycbcr(center, pixel(p + x - y))
        + distance_ycbcr(pixel(p + 2*x), diagonal)
        + distance_ycbcr(diagonal, pixel(p + 2*y));
    let along = 4.0 * distance_ycbcr(center, diagonal)
        + distance_ycbcr(pixel(p - x), south)
        + distance_ycbcr(south, pixel(p + x + 2*y))
        + distance_ycbcr(pixel(p - y), east)
        + distance_ycbcr(east, pixel(p + 2*x + y));
    if across >= along || all(center == east) || all(center == south) { return 0u; }
    return select(1u, 2u, 3.6 * across < along);
}

fn coverage(q: vec2<u32>, shallow: bool, steep: bool, line: bool) -> f32 {
    let d = vec2<i32>(vec2(scale - 1u) - q);
    if !line {
        if any(d > vec2(1)) { return 0.0; }
        if all(d == vec2(0)) {
            return array(0.21, 0.45, 0.68)[scale - 2u];
        }
        return select(0.0, 0.09, scale == 4u && d.x + d.y == 1);
    }
    if shallow && steep {
        if all(d == vec2(0)) { return select(5.0 / 6.0, 1.0, scale >= 3u); }
        if scale == 2u { return select(0.0, 0.25, d.x + d.y == 1); }
        if scale == 4u && d.x + d.y == 1 { return 1.0; }
        if scale == 4u && all(d == vec2(1)) { return 1.0 / 3.0; }
    }
    var w = 0.0;
    if shallow {
        w = clamp(0.75 + 0.5 * f32(i32(scale) - 2 - d.x - 2*d.y), 0.0, 1.0);
    }
    if steep {
        w = max(w, clamp(0.75 + 0.5 * f32(i32(scale) - 2 - d.y - 2*d.x), 0.0, 1.0));
    }
    if !shallow && !steep {
        w = clamp(0.5 * f32(i32(scale) - 1) - f32(d.x + d.y) + 0.0, 0.0, 1.0);
        if scale == 3u && d.x + d.y == 1 { w = 0.125; }
        if scale == 3u && d.x + d.y == 0 { w = 0.875; }
    }
    return w;
}

struct Blend {
    color: vec4<f32>,
    shallow: bool,
    steep: bool,
    line: bool,
}

const X = array(vec2(1, 0), vec2(0, 1), vec2(-1, 0), vec2(0, -1));
const Y = array(vec2(0, 1), vec2(-1, 0), vec2(0, -1), vec2(1, 0));

fn classify(p: vec2<i32>, center: vec4<f32>, mode: array<u32, 4>, i: u32) -> Blend {
    let x = X[i];
    let y = Y[i];
    let east = pixel(p + x);
    let south = pixel(p + y);
    let diagonal = pixel(p + x + y);
    let west_south = pixel(p - x + y);
    let north_east = pixel(p + x - y);
    let shallow_distance = distance_ycbcr(east, west_south);
    let steep_distance = distance_ycbcr(south, north_east);
    let shallow = 2.2 * shallow_distance <= steep_distance
        && any(center != west_south) && any(pixel(p - x) != west_south);
    let steep = 2.2 * steep_distance <= shallow_distance
        && any(center != north_east) && any(pixel(p - y) != north_east);
    let island = similar(west_south, south) && similar(south, diagonal)
        && similar(diagonal, east) && similar(east, north_east) && !similar(center, diagonal);
    let line = mode[i] == 2u || (!island
        && !(mode[(i + 3u) % 4u] != 0u && !similar(center, west_south))
        && !(mode[(i + 1u) % 4u] != 0u && !similar(center, north_east)));
    let c = select(south, east, distance_ycbcr(center, east) <= distance_ycbcr(center, south));
    return Blend(vec4(c.rgb * c.a, c.a), shallow, steep, line);
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= textureDimensions(source)) { return; }
    let p = vec2<i32>(id.xy);
    let center = pixel(p);
    var mode: array<u32, 4>;
    var blends: array<Blend, 4>;
    for (var i = 0u; i < 4u; i++) {
        mode[i] = corner(p, X[i], Y[i], center);
    }
    for (var i = 0u; i < 4u; i++) {
        if mode[i] != 0u { blends[i] = classify(p, center, mode, i); }
    }
    for (var dy = 0u; dy < scale; dy++) {
        for (var dx = 0u; dx < scale; dx++) {
            var q = vec2(dx, dy);
            var color = vec4(center.rgb * center.a, center.a);
            for (var i = 0u; i < 4u; i++) {
                if mode[i] != 0u {
                    let b = blends[i];
                    color = mix(color, b.color, coverage(q, b.shallow, b.steep, b.line));
                }
                q = vec2(q.y, scale - 1u - q.x);
            }
            let out_pos = vec2<i32>(id.xy * scale + vec2(dx, dy));
            textureStore(target_image, out_pos, vec4(color.rgb / max(color.a, 1e-8), color.a));
        }
    }
}
