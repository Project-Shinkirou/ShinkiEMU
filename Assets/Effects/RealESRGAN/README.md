# Real-ESRGAN AnimeVideo v3

The shader implements [SRVGGNetCompact](https://github.com/xinntao/Real-ESRGAN/blob/master/realesrgan/archs/srvgg_arch.py) from Xintao Wang and the Real-ESRGAN contributors under the BSD-3-Clause [license](LICENSE). The checkpoint is distributed by [upstream](https://github.com/xinntao/Real-ESRGAN/releases/download/v0.2.5.0/realesr-animevideov3.pth).

The upstream `.pth` file has SHA-256 `b8a8376811077954d82ca3fcf476f1ac3da3e8a68a4f4d71363008000a18b75d`. With Python and PyTorch installed, convert it once.

```sh
python convert_srvgg.py realesr-animevideov3.pth realesr-animevideov3-x4.shinki-srvgg
```

Place the resulting file under `effects/models` in the Manager data directory (`SHINKI_EMU_DATA_DIR` if set). The 2× and 3× choices use native checkpoints named `realesr-animevideov3-x2.shinki-srvgg` and `realesr-animevideov3-x3.shinki-srvgg` if present. Otherwise they run the upstream 4× model and resize the result with Lanczos3. Use `--scale 2` or `--scale 3` only with a checkpoint trained for that scale. In saved settings, the `real_esr_anime_video_v3` stage accepts an optional `model_path` pointing to a checkpoint converted for the selected scale.

The version 1 file starts with the 12 bytes `SHINKISRVGG\0`, followed by seven little-endian u32 values: version, scale, input channels, output channels, feature channels, body convolution count, and weight precision in bits. The next 32 bytes are the SHA-256 digest of the weight payload. Each layer contains its convolution weights in PyTorch OIHW order, then its biases, then per-channel PReLU slopes for the 17 activated layers. The converter defaults to binary16 storage and also supports `--precision 32`. Manager checks the architecture, byte count, checksum, and finite values before upload.

WGSL accumulates in f32 and stores intermediate features in two bounded RGBA16Float tile arrays. A halo covers the 18-layer receptive field at tile boundaries. As requested for Manager, reconstruction uses a bilinear RGB residual base and preserves bilinearly interpolated alpha. Upstream PyTorch uses nearest-neighbor for its RGB base. The runtime requires the built-in WGPU backend and the converted weights.
