"""uv run --with ncnn --with numpy reference.py <models-se directory>"""
from pathlib import Path
import sys

import ncnn
import numpy as np

root = Path(sys.argv[1])
for name in ("up2x-no-denoise", "up2x-conservative", "up4x-no-denoise"):
    scale = int(name[2])
    net = ncnn.Net()
    net.opt.num_threads = 2
    net.opt.use_packing_layout = False
    assert net.load_param(str(root / (name + ".param"))) == 0
    assert net.load_model(str(root / (name + ".bin"))) == 0
    pad = 18 if scale == 2 else 19
    rgb = ((np.arange(9 * 7 * 3) * 37 % 256).astype(np.float32) / 255).reshape(7, 9, 3)
    padded = np.pad(rgb, ((pad, pad+1), (pad, pad+1), (0, 0)), mode="reflect")
    pixels = np.ascontiguousarray(padded.transpose(2, 0, 1))
    x = ncnn.Mat(pixels).clone()
    ex = net.create_extractor()
    assert ex.input("in0", x) == 0
    status, y = ex.extract("out0")
    assert status == 0
    result = y.numpy().transpose(1, 2, 0)[:7*scale, :9*scale].copy()
    if scale == 4:
        result += rgb.repeat(4, axis=0).repeat(4, axis=1)
    assert np.isfinite(result).all(), name
    print(name, result.min(), result.max())
    np.rint(np.clip(result, 0, 1) * 255).astype("u1").tofile(Path(__file__).parent / (name + ".ref"))
