struct Layer {
    offset: u32,
    inputs: u32,
    outputs: u32,
    scale: u32,
}

struct Tile {
    origin: vec2<u32>,
    extent: vec2<u32>,
    start: vec2<u32>,
    feature_extent: vec2<u32>,
}

@group(0) @binding(6) var<uniform> tile: Tile;

@group(0) @binding(0) var base_image: texture_2d<f32>;
@group(0) @binding(1) var features: texture_2d_array<f32>;
@group(0) @binding(2) var feature_out: texture_storage_2d_array<rgba16float, write>;
@group(0) @binding(3) var image_out: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(4) var<storage, read> weights: array<f32>;
@group(0) @binding(5) var<uniform> layer: Layer;

fn accumulate(sum: vec4<f32>, sample: f32, index: u32) -> vec4<f32> {
    let stride = layer.inputs * 9u;
    return sum + sample * vec4(weights[index], weights[index + stride],
        weights[index + 2u * stride], weights[index + 3u * stride]);
}

fn convolution(p: vec2<i32>, out_channel: u32, size: vec2<i32>, count: u32) -> vec4<f32> {
    let stride = layer.inputs * 9u;
    let bias = layer.offset + stride * layer.outputs + out_channel;
    var sum = vec4(0.0);
    for (var c = 0u; c < count; c++) { sum[c] = weights[bias + c]; }
    let start = layer.offset + out_channel * stride;
    for (var dy = 0u; dy < 3u; dy++) {
        for (var dx = 0u; dx < 3u; dx++) {
            let tap = p + vec2<i32>(i32(dx) - 1, i32(dy) - 1);
            // PyTorch Conv2d pads every layer with zeros.
            if any(tap < vec2(0)) || any(tap >= size) { continue; }
                for (var group = 0u; group < 16u; group++) {
                    let c = textureLoad(features, tap, i32(group), 0);
                    for (var i = 0u; i < 4u; i++) {
                        let index = start + (group * 4u + i) * 9u + dy * 3u + dx;
                        if count == 4u {
                            sum = accumulate(sum, c[i], index);
                        } else {
                            for (var j = 0u; j < count; j++) {
                                sum[j] += c[i] * weights[index + j * stride];
                            }
                        }
                    }
                }
        }
    }
    return sum;
}

fn activated(sum: vec4<f32>, channel: u32) -> vec4<f32> {
    let p = layer.offset + layer.outputs * (layer.inputs * 9u + 1u) + channel;
    let slope = vec4(weights[p], weights[p+1u], weights[p+2u], weights[p+3u]);
    return select(sum * slope, sum, sum >= vec4(0.0));
}

@compute @workgroup_size(8, 8)
fn first_layer(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(base_image);
    if any(id.xy >= tile.feature_extent) { return; }
    let p = vec2<i32>(id.xy + tile.start);
    let channel = id.z * 4u;
    let bias = layer.offset + 64u * 27u + channel;
    var sum = vec4(weights[bias], weights[bias+1u], weights[bias+2u], weights[bias+3u]);
    for (var dy = 0u; dy < 3u; dy++) {
        for (var dx = 0u; dx < 3u; dx++) {
            let tap = p + vec2<i32>(i32(dx) - 1, i32(dy) - 1);
            if any(tap < vec2(0)) || any(tap >= vec2<i32>(size)) { continue; }
            let c = textureLoad(base_image, tap, 0);
            for (var i = 0u; i < 3u; i++) {
                sum = accumulate(sum, c[i], layer.offset + channel * 27u + i * 9u + dy * 3u + dx);
            }
        }
    }
    textureStore(feature_out, vec2<i32>(id.xy), i32(id.z), activated(sum, channel));
}

@compute @workgroup_size(8, 8)
fn body_layer(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = tile.feature_extent;
    if any(id.xy >= size) { return; }
    let p = vec2<i32>(id.xy);
    let channel = id.z * 4u;
    let sum = convolution(p, channel, vec2<i32>(size), 4u);
    textureStore(feature_out, p, i32(id.z), activated(sum, channel));
}

fn sample_base(p: vec2<f32>) -> vec4<f32> {
    let i = vec2<i32>(floor(p));
    let hi = vec2<i32>(textureDimensions(base_image)) - 1;
    let lo = clamp(i, vec2(0), hi);
    let next = clamp(i + 1, vec2(0), hi);
    let f = fract(p);
    return mix(mix(textureLoad(base_image, lo, 0), textureLoad(base_image, vec2(next.x, lo.y), 0), f.x),
               mix(textureLoad(base_image, vec2(lo.x, next.y), 0), textureLoad(base_image, next, 0), f.x), f.y);
}

@compute @workgroup_size(8, 8)
fn reconstruct(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= tile.extent * layer.scale) { return; }
    let dst = id.xy + tile.origin * layer.scale;
    let p = vec2<i32>(id.xy / layer.scale + tile.origin - tile.start);
    let sub = id.xy % layer.scale;
    let phase = sub.y * layer.scale + sub.x;
    let phases = layer.scale * layer.scale;
    let size = vec2<i32>(tile.feature_extent);
    let residual = vec3(convolution(p, phase, size, 1u).x,
        convolution(p, phases + phase, size, 1u).x,
        convolution(p, 2u * phases + phase, size, 1u).x);
    let base = sample_base((vec2<f32>(dst) + 0.5) / f32(layer.scale) - 0.5);
    textureStore(image_out, vec2<i32>(dst), vec4(clamp(base.rgb + residual, vec3(0.0), vec3(1.0)), base.a));
}
