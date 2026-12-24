# ArtCNN C4F16 and C4F32

The embedded weights are rearranged from [ArtCNN ONNX](https://github.com/Artoriuz/ArtCNN/tree/0837e5326e710f49e2ab0a8d995da0708047442e/ONNX) by João Chrisóstomo, under the [MIT license](LICENSE). The WGSL implementation follows the ONNX graph, including zero padding, the long skip connection and DepthToSpace. It operates on encoded BT.709 luma, with bilinear chroma. Each 128 × 128 input tile includes up to seven pixels of context on each side.

To regenerate the weights and reference outputs, download ArtCNN_C4F16.onnx and ArtCNN_C4F32.onnx from that revision into one directory, then run

```sh
uv run --with onnx --with numpy Assets/Effects/ArtCNN/convert.py <onnx-directory>
cargo test -p shinki-emu-filter --lib artcnn -- --ignored
```

The test compares both models against ONNX ReferenceEvaluator on a grayscale pattern crossing a tile boundary. A one-code-value tolerance accounts for floating point and RGBA8 rounding.
