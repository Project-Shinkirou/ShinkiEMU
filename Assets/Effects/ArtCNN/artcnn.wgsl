struct Params {
    origin: vec2u, size: vec2u,
    start: vec2u, end: vec2u,
    layer: u32, channels: u32, offset: u32, src: u32,
    dst: u32, pad0: u32, pad1: u32, pad2: u32,
}
@group(0) @binding(0) var image: texture_2d<f32>;
@group(0) @binding(1) var result: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(2) var<storage, read> weights: array<vec4f>;
@group(0) @binding(3) var<storage, read_write> features: array<vec4f>;
@group(0) @binding(4) var<uniform> p: Params;

fn luma(rgb: vec3f) -> f32 { return dot(rgb,vec3f(0.2126,0.7152,0.0722)); }
fn sample_at(q: vec2i) -> vec4f {
    return textureLoad(image,clamp(q,vec2i(0),vec2i(textureDimensions(image))-1),0);
}
fn interpolate(pos: vec2f) -> vec4f {
    let a = vec2i(floor(pos));
    let t = fract(pos);
    return mix(mix(sample_at(a),sample_at(a+vec2i(1,0)),t.x),
               mix(sample_at(a+vec2i(0,1)),sample_at(a+vec2i(1,1)),t.x),t.y);
}
@compute @workgroup_size(8,8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    if any(id.xy >= p.size) { return; }
    let q = p.origin + id.xy;
    if p.layer == 6u && (any(q < p.start) || any(q >= p.end)) { return; }
    let groups = p.channels / 4u;
    let index = (id.y*p.size.x+id.x)*groups+id.z;
    let outputs = select(groups,1u,p.layer==6u);
    var sums = weights[p.offset+id.z];
    for(var k=0u;k<9u;k++){
        let n = vec2i(id.xy)+vec2i(i32(k%3u)-1,i32(k/3u)-1);
        if any(n<vec2i(0)) || any(n>=vec2i(p.size)) {continue;}
        if p.layer==0u {
            let y = luma(textureLoad(image,vec2i(p.origin)+n,0).rgb);
            for(var j=0u;j<4u;j++){
                let w=(id.z*4u+j)*9u+k;
                sums[j]+=y*weights[p.offset+outputs+w/4u][w%4u];
            }
        } else {
            let base=p.src+(u32(n.y)*p.size.x+u32(n.x))*groups;
            for(var g=0u;g<groups;g++){
                let v=features[base+g];
                let w=p.offset+outputs+(id.z*36u+k)*groups+g;
                sums+=vec4f(dot(v,weights[w]),dot(v,weights[w+9u*groups]),
                    dot(v,weights[w+18u*groups]),dot(v,weights[w+27u*groups]));
            }
        }
    }
    if p.layer==6u {
        for(var j=0u;j<4u;j++){
            let d=q*2u+vec2u(j%2u,j/2u);
            let c=interpolate((vec2f(d)+0.5)*0.5-0.5);
            textureStore(result,d,vec4f(c.rgb+vec3f(clamp(sums[j],0.0,1.0)-luma(c.rgb)),c.a));
        }
    } else {
        if p.layer==5u {sums+=features[index];}
        else if p.layer!=0u {sums=max(sums,vec4f(0.0));}
        features[p.dst+index]=sums;
    }
}
