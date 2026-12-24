// Dimensions and addresses are in vec4 groups, including padded RGB.
struct Params {
    src: vec4u, dst: vec4u, skip: vec4u,
    kind: u32, kernel: u32, stride: u32, activation: u32,
    weights: u32, scale: u32, tx: u32, ty: u32,
}
@group(0) @binding(0) var image: texture_2d<f32>;
@group(0) @binding(1) var result: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(2) var<storage, read> model: array<vec4f>;
@group(0) @binding(3) var<storage, read_write> data: array<vec4f>;
@group(0) @binding(4) var<uniform> p: Params;

fn addr(t:vec4u,xy:vec2u,z:u32)->u32{
    return t.w+(xy.y*t.x+xy.x)*t.z+z;
}
fn mirror(v:i32,dim:i32)->i32{
    let n=max(1,dim-1);
    return n-abs(abs(v)%(2*n)-n);
}
// Kernel memory order is [y, x, input channel, output group].
// Adjacent lanes read adjacent output groups. A lane reuses each set of
// weights across four pixels without materializing an im2col buffer.
fn accumulate(sum: vec4f, v: vec4f, m: mat4x4f) -> vec4f {
    return sum + m * v;
}
fn activate(s: vec4f) -> vec4f {
    switch p.activation {
        case 1u: { return max(s, vec4f(0.0)); }
        case 2u: { return max(s, s * 0.1); }
        case 4u: { return 1.0 / (1.0 + exp(-s)); }
        default: { return s; }
    }
}
fn matrix(i: u32) -> mat4x4f {
    let n = p.dst.z;
    return mat4x4f(model[i], model[i+n], model[i+2u*n], model[i+3u*n]);
}
@compute @workgroup_size(16,4)
fn conv(@builtin(global_invocation_id) id: vec3u) {
    // Unit-stride 3x3 is the dominant path. Give the compiler fixed loop
    // bounds and addresses without duplicating the accumulation code.
    if p.kernel == 3u && p.stride == 1u {
        conv_pixels(id, 3u, 1u);
    } else {
        conv_pixels(id, p.kernel, p.stride);
    }
}
fn conv_pixels(id: vec3u, kernel: u32, stride: u32) {
    let xy = vec2u(id.y*4u, id.z);
    let z = id.x;
    if z >= p.dst.z || xy.x >= p.dst.x { return; }
    var a = model[p.weights+z];
    var b = a;
    var c = a;
    var d = a;
    let step = p.src.z * stride;
    let last = p.dst.x - 1u - xy.x;
    let bstep = min(1u,last)*step;
    let cstep = min(2u,last)*step;
    let dstep = min(3u,last)*step;
    var w = p.weights+p.dst.z+z;
    for (var y=0u; y<kernel; y++) {
        let base = addr(p.src,xy*stride+vec2u(0,y),0u);
        for (var g=0u; g<kernel*p.src.z; g++) {
            let m = matrix(w);
            a = accumulate(a,data[base+g],m);
            b = accumulate(b,data[base+g+bstep],m);
            c = accumulate(c,data[base+g+cstep],m);
            d = accumulate(d,data[base+g+dstep],m);
            w += 4u*p.dst.z;
        }
    }
    let out = addr(p.dst,xy,z);
    data[out] = activate(a);
    if last>=1u { data[out+p.dst.z] = activate(b); }
    if last>=2u { data[out+2u*p.dst.z] = activate(c); }
    if last>=3u { data[out+3u*p.dst.z] = activate(d); }
}

// Only kernel positions with matching parity contribute to stride-2 deconvolution.
fn deconv(id: vec3u) -> vec4f {
    var sum = model[p.weights+id.z];
    let v = id.xy + select(0u,3u,p.kernel==4u);
    for (var y=v.y%2u; y<p.kernel; y+=2u) {
        for (var x=v.x%2u; x<p.kernel; x+=2u) {
            let base = addr(p.src,(v-vec2u(x,y))/2u,0u);
            var w = p.weights+p.dst.z+id.z+(y*p.kernel+x)*p.src.z*4u*p.dst.z;
            for (var g=0u; g<p.src.z; g++) {
                sum = accumulate(sum,data[base+g],matrix(w));
                w += 4u*p.dst.z;
            }
        }
    }
    return activate(sum);
}

// For GAP only, skip holds the accumulator address, phase and sample count.
// One workgroup owns one channel group. No atomics or host readbacks.
var<workgroup> partial: array<vec4f,64>;
@compute @workgroup_size(64)
fn pool(@builtin(local_invocation_index) lane:u32, @builtin(workgroup_id) wg:vec3u) {
    let z = wg.x;
    let dst = p.dst.w+z;
    let index = p.skip.x+z;
    if p.skip.y==3u {
        if lane==0u { data[dst] = data[index]/f32(p.skip.z); }
        return;
    }
    let count = p.src.x*p.src.y;
    var sum = vec4f(0.0);
    for (var i=lane;i<count;i+=64u) {
        sum += data[p.src.w+i*p.src.z+z];
    }
    partial[lane] = sum;
    for (var stride=32u;stride>0u;stride/=2u) {
        workgroupBarrier();
        if lane<stride { partial[lane] += partial[lane+stride]; }
    }
    if lane==0u {
        let mean = partial[0]/f32(count);
        data[dst] = mean;
        if p.skip.y==1u { data[index] = mean; }
        if p.skip.y==2u { data[index] += mean; }
    }
}
@compute @workgroup_size(8,8)
fn main(@builtin(global_invocation_id) raw: vec3u,
        @builtin(local_invocation_index) lane: u32,
        @builtin(workgroup_id) group: vec3u) {
    var id = raw;
    // Transposed convolutions store contiguous channel groups. Map adjacent
    // lanes to the same source pixel and consecutive weights, including
    // partial 8x8 blocks. The host still dispatches one group per channel.
    if p.kind == 2u {
        let n = group.z * 64u + lane;
        let pixel = n / p.dst.z;
        id = vec3u(group.xy * 8u + vec2u(pixel % 8u, pixel / 8u), n % p.dst.z);
    }
    if any(id.xy>=p.dst.xy){return;}
    let dest=addr(p.dst,id.xy,id.z);
    let origin=vec2u(p.tx,p.ty);
    switch p.kind {
        case 0u:{
            let padded=vec2i(origin+id.xy)-select(18,19,p.scale==4u);
            let size=vec2i(textureDimensions(image));
            let q=vec2i(mirror(padded.x,size.x),mirror(padded.y,size.y));
            data[dest]=vec4f(textureLoad(image,q,0).rgb,0.0);
        }
        case 4u:{data[dest]=data[addr(p.src,id.xy,id.z)]*data[p.skip.w+id.z];}
        case 5u:{
            let crop=(p.skip.xy-p.src.xy)/2u;
            data[dest]=data[addr(p.src,id.xy,id.z)]+data[addr(p.skip,id.xy+crop,id.z)];
        }
        case 6u:{
            let pos=origin*p.scale+id.xy;
            if any(pos>=textureDimensions(result)){return;}
            let original=textureLoad(image,pos/p.scale,0);
            var rgb=vec3f(0.0);
            if p.scale==4u {
                let k=(id.y%2u)*2u+id.x%2u;
                let base=addr(p.src,id.xy/2u+1u,0u);
                rgb=original.rgb+vec3f(data[base][k],data[base+1u][k],data[base+2u][k]);
            }else{rgb=data[addr(p.src,id.xy,0u)].rgb;}
            textureStore(result,pos,vec4f(rgb,original.a));
        }
        default:{data[dest]=deconv(id);}
    }
}
