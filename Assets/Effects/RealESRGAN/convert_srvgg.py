"""Convert a local SRVGGNetCompact PyTorch checkpoint to ShinkiEMU weights."""

import argparse
import array
import hashlib
from pathlib import Path
import struct
import sys


def convert(state, scale, precision):
    if set(state) != {
        f"body.{2 * i + part}.{name}"
        for i in range(18)
        for part, names in ((0, ("weight", "bias")), (1, ("weight",) if i < 17 else ()))
        for name in names
    }:
        raise ValueError("Expected exactly 18 convolutions and 17 PReLU layers")

    def tensor(key, shape):
        import torch

        value = state[key]
        if not isinstance(value, torch.Tensor) or tuple(value.shape) != shape:
            raise ValueError(f"{key}: expected tensor shape {shape}")
        if not value.is_floating_point():
            raise ValueError(f"{key}: expected floating-point tensor")
        dtype = torch.float16 if precision == 16 else torch.float32
        value = value.detach().to(dtype).contiguous().view(-1)
        if not torch.isfinite(value).all():
            raise ValueError(f"{key}: non-finite value after conversion")
        if precision == 16:
            raw = array.array("H", (v & 0xFFFF for v in value.view(torch.int16).tolist()))
        else:
            raw = array.array("f", value.tolist())
        if sys.byteorder != "little":
            raw.byteswap()
        return raw.tobytes()

    payload = bytearray()
    for index in range(18):
        inputs = 3 if index == 0 else 64
        outputs = 3 * scale * scale if index == 17 else 64
        payload.extend(tensor(f"body.{2 * index}.weight", (outputs, inputs, 3, 3)))
        payload.extend(tensor(f"body.{2 * index}.bias", (outputs,)))
        if index < 17:
            payload.extend(tensor(f"body.{2 * index + 1}.weight", (outputs,)))
    return (struct.pack("<12s7I", b"SHINKISRVGG\0", 1, scale, 3, 3, 64, 16, precision)
            + hashlib.sha256(payload).digest() + payload)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("checkpoint", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--scale", type=int, choices=(2, 3, 4), default=4)
    parser.add_argument("--precision", type=int, choices=(16, 32), default=16)
    args = parser.parse_args()

    import torch

    state = torch.load(args.checkpoint, map_location="cpu", weights_only=True)
    for key in ("params_ema", "params"):
        if key in state:
            state = state[key]
            break
    result = convert(state, args.scale, args.precision)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with args.output.open("xb") as output:
        output.write(result)


if __name__ == "__main__":
    main()
