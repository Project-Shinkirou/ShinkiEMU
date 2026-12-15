// WebGPU presentation adapter. Manager selects and validates the chain.
// The compute shaders are copied byte-for-byte from Assets/Effects/Builtin.
const presentShader = `
@group(0) @binding(0) var frame: texture_2d<f32>;
@group(0) @binding(1) var filtering: sampler;
struct Varying { @builtin(position) position: vec4f, @location(0) uv: vec2f }
@vertex fn vertex(@builtin(vertex_index) index:u32) -> Varying {
  let uv=vec2f(f32((index<<1u)&2u), f32(index&2u));
  return Varying(vec4f(uv*vec2f(2.,-2.)+vec2f(-1.,1.),0.,1.),uv);
}
@fragment fn fragment(in:Varying)->@location(0) vec4f{
  return textureSample(frame,filtering,in.uv);
}`

export async function presentation(output, plan, report) {
  if (!plan.passes.length && plan.scaling !== 'lanczos3' && !plan.period)
    return null
  const adapter = await navigator.gpu?.requestAdapter()
  if (!adapter) throw Error('WebGPU unavailable')
  const device = await adapter.requestDevice()
  const context = output.getContext('webgpu')
  const format = navigator.gpu.getPreferredCanvasFormat()

  device.onuncapturederror = (e) => report(e.error)
  device.lost.then((info) => {
    if (info.reason !== 'destroyed') report(Error(info.message))
  })
  const passes = [...plan.passes]
  if (plan.scaling === 'lanczos3')
    passes.push({
      source: 'lanczos3',
      entry: 'direct',
      constants: {},
      output: true,
    })
  const stages = await Promise.all(
    passes.map(async (stage) => {
      const response = await fetch(
        new URL('./effects/' + stage.source + '.wgsl', import.meta.url),
      )
      if (!response.ok) throw Error('Missing shader ' + stage.source)
      const module = device.createShaderModule({ code: await response.text() })
      const pipeline = await device.createComputePipelineAsync({
        layout: 'auto',
        compute: {
          module,
          entryPoint: stage.entry,
          constants: stage.constants,
        },
      })
      return { ...stage, pipeline }
    }),
  )
  const module = device.createShaderModule({ code: presentShader })
  const pipeline = await device.createRenderPipelineAsync({
    layout: 'auto',
    vertex: { module, entryPoint: 'vertex' },
    fragment: { module, entryPoint: 'fragment', targets: [{ format }] },
  })
  const mode = plan.scaling === 'nearest' ? 'nearest' : 'linear'
  const sampler = device.createSampler({ minFilter: mode, magFilter: mode })
  let textures = [],
    dispatches = [],
    bind,
    waiting = false
  const limit = device.limits.maxTextureDimension2D
  function resize(width, height) {
    if (width === textures[0]?.width && height === textures[0].height) return
    // Bound the complete chain before allocating any of its intermediate textures.
    let w = width,
      h = height,
      pixels = w * h
    const sizes = stages.map((stage) => {
      w = stage.output ? width : Math.round(w * stage.scale)
      h = stage.output ? height : Math.round(h * stage.scale)
      pixels += w * h
      if (w > limit || h > limit || pixels > 64 * 1024 * 1024)
        throw Error('SHINKI_EMU_FILTER_SIZE')
      return [w, h]
    })
    output.width = width
    output.height = height
    for (const t of textures) t.destroy()
    textures = [[width, height], ...sizes].map(([width, height], i) =>
      device.createTexture({
        size: [width, height],
        format: 'rgba8unorm',
        usage:
          GPUTextureUsage.TEXTURE_BINDING |
          (i
            ? GPUTextureUsage.STORAGE_BINDING
            : GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.COPY_DST),
      }),
    )
    dispatches = stages.map(({ pipeline, source }, i) => {
      const [w, h] =
        source === 'scale2x'
          ? [textures[i].width, textures[i].height]
          : sizes[i]
      const group = device.createBindGroup({
        layout: pipeline.getBindGroupLayout(0),
        entries: [
          { binding: 0, resource: textures[i].createView() },
          { binding: 1, resource: textures[i + 1].createView() },
        ],
      })
      return { group, pipeline, w, h }
    })
    bind = device.createBindGroup({
      layout: pipeline.getBindGroupLayout(0),
      entries: [
        { binding: 0, resource: textures.at(-1).createView() },
        { binding: 1, resource: sampler },
      ],
    })
  }
  const draw = (canvas) => {
    if (waiting) return false
    resize(canvas.width, canvas.height)
    device.queue.copyExternalImageToTexture(
      { source: canvas },
      { texture: textures[0] },
      [canvas.width, canvas.height],
    )
    const encoder = device.createCommandEncoder()
    for (const { group, pipeline, w, h } of dispatches) {
      const pass = encoder.beginComputePass()
      pass.setPipeline(pipeline)
      pass.setBindGroup(0, group)
      pass.dispatchWorkgroups(Math.ceil(w / 8), Math.ceil(h / 8))
      pass.end()
    }
    const pass = encoder.beginRenderPass({
      colorAttachments: [
        {
          view: context.getCurrentTexture().createView(),
          loadOp: 'clear',
          storeOp: 'store',
          clearValue: [0, 0, 0, 1],
        },
      ],
    })
    pass.setPipeline(pipeline)
    pass.setBindGroup(0, bind)
    pass.draw(3)
    pass.end()
    device.queue.submit([encoder.finish()])
    waiting = true
    device.queue.onSubmittedWorkDone().then(() => {
      waiting = false
    }, report)
    return true
  }
  draw.activate = () =>
    context.configure({ device, format, alphaMode: 'opaque' })
  draw.destroy = () => device.destroy()
  return draw
}
