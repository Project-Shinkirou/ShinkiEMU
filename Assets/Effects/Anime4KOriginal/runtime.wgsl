// Anime4K v4.0.1 port; see LICENSE and the vendored GLSL notices.

fn anime_load(image: texture_2d<f32>, p: vec2<i32>) -> vec4<f32> {
    let hi = vec2<i32>(textureDimensions(image)) - 1;
    return textureLoad(image, clamp(p, vec2(0), hi), 0);
}

fn anime_sample(image: texture_2d<f32>, p: vec2<f32>) -> vec4<f32> {
    let i = vec2<i32>(floor(p));
    let f = fract(p);
    return mix(mix(anime_load(image, i), anime_load(image, i + vec2(1, 0)), f.x),
               mix(anime_load(image, i + vec2(0, 1)), anime_load(image, i + vec2(1, 1)), f.x), f.y);
}
