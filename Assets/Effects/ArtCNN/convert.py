"""uv run --with onnx --with numpy convert.py <directory containing both upstream ONNX files>"""
import hashlib
from pathlib import Path
import sys

import numpy as np
import onnx
from onnx.reference import ReferenceEvaluator

# https://github.com/Artoriuz/ArtCNN/tree/0837e5326e710f49e2ab0a8d995da0708047442e/ONNX
for channels, digest in (
    (16, "7a6436299b8c757dbb7084ac39a25c310db1941133e73d1ee3e74c8b3bddc1ca"),
    (32, "b1a1130469a0538d4484fc3d6ca39854ef3906a3a01df8799997b6ed0408f6ea"),
):
    path = Path(sys.argv[1]) / f"ArtCNN_C4F{channels}.onnx"
    if hashlib.sha256(path.read_bytes()).hexdigest() != digest:
        raise ValueError(path)
    model = onnx.load(path)
    data = {w.name: onnx.numpy_helper.to_array(w) for w in model.graph.initializer}
    dest = Path(__file__).parent / path.stem
    with dest.with_suffix(".bin").open("wb") as stream:
        for node in model.graph.node:
            if node.op_type == "Conv":
                weights, bias = (data[name] for name in node.input[1:])
                bias.astype("<f4").tofile(stream)
                weights.transpose(0, 2, 3, 1).astype("<f4").tofile(stream)
    image = ((np.arange(137 * 7) * 37 % 256).astype(np.float32) / 255).reshape(1, 1, 7, 137)
    result = ReferenceEvaluator(model).run(None, {"input": image})[0]
    np.rint(result * 255).astype("u1").tofile(dest.with_suffix(".ref"))
