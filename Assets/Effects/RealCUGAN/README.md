# Real-CUGAN SE

Manager's WGSL implementation follows the [Real-CUGAN](https://github.com/bilibili/ailab/tree/main/Real-CUGAN) SE models exported for [ncnn](https://github.com/nihui/realcugan-ncnn-vulkan/tree/395302c5c70f1bff604c974e92e0a87e45c9f9ee/models/models-se). The runtime uses external checkpoints. Copy the desired files into `<Manager data directory>/effects/models/realcugan-se/`. If set, SHINKI_EMU_DATA_DIR replaces the data directory.

| Preset | Upstream checkpoint |
| --- | --- |
| 2× | [up2x-no-denoise.bin](https://raw.githubusercontent.com/nihui/realcugan-ncnn-vulkan/395302c5c70f1bff604c974e92e0a87e45c9f9ee/models/models-se/up2x-no-denoise.bin) |
| Conservative 2× | [up2x-conservative.bin](https://raw.githubusercontent.com/nihui/realcugan-ncnn-vulkan/395302c5c70f1bff604c974e92e0a87e45c9f9ee/models/models-se/up2x-conservative.bin) |
| 4× | [up4x-no-denoise.bin](https://raw.githubusercontent.com/nihui/realcugan-ncnn-vulkan/395302c5c70f1bff604c974e92e0a87e45c9f9ee/models/models-se/up4x-no-denoise.bin) |

The loader checks SHA-256 before interpreting the FP16 weights. The graph is fixed in Rust. No .param file or ncnn library is required at runtime. The 4× graph includes pixel shuffle and nearest-neighbor residual addition.

These presets only affect immutable textures registered by a compatible GPU scene core. They are skipped for full-frame presentation. The 64 × 64 sampling grid uses reflected context at image boundaries and adjacent image samples elsewhere. Multi-tile images use sampled SyncGap. A preliminary sweep evaluates representative tiles through the fourth global average pooling (GAP) layer. Each axis is divided into roughly three-tile intervals with at least two samples when possible. The GPU averages all sampled tile means separately for each of the four layers. Every tile in the output sweep uses those shared means. This approximates full-image attention. Changing the crop or grid can change the sampled means, including pixels away from the boundary. Single-tile inputs use their own means. No TTA is applied.

The FP32 kernels use HWIO weights packed four output channels at a time. Each forward convolution invocation handles four horizontal pixels. Transposed convolutions skip kernel positions of the wrong parity. A dimension-specific dispatch schedule and dynamic uniform offsets avoid per-layer bind groups. The output sweep uses 96 × 96 source tiles for 2× on discrete desktop GPUs with sufficient storage binding capacity. This reduces repeated halo work without changing the 64 × 64 statistics grid. Other configurations retain 64 × 64 output tiles. Asset jobs submit up to three wide tiles or six regular tiles between cancellation checks and GPU waits. A content cache hit drops intermediate targets and feature buffers while keeping the compiled pipelines and weights available for later misses. The scratch buffer includes 96 additional vec4 values for the shared means. The dispatch schedule also consumes GPU memory proportional to tile count.

## Validation

To regenerate the RGB references, put the three matching .param files and .bin files together and run

```sh
uv run --with ncnn --with numpy Assets/Effects/RealCUGAN/reference.py <models-se-directory>
```

Set SHINKI_CUGAN_TEST_DIR to the parent of realcugan-se and run

```sh
cargo test -p shinki-emu-filter --lib cugan -- --include-ignored
cargo test -p shinki-emu-render --lib cugan_asset -- --ignored
```

The filter tests compare odd-size single-tile inputs against ncnn, check the feature buffer layout for all tile sizes and exercise cross-tile consistency and reuse across different images. The render test checks a transparent sprite crossing a tile boundary.
