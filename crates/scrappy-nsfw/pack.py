"""Packs Marqo's NSFW model for `src/lib.rs`: each row of a matrix as whole numbers from -127 to 127 and one scale, a quarter
of the size; the few single values as they are. Prints how sure the packed model is of the test's picture, as a reference
worked out apart from the Rust one.

Usage: python pack.py <model.safetensors>   (needs numpy; the file: huggingface.co/Marqo/nsfw-image-detection-384)"""

import hashlib
import json
import struct
import sys
from math import erf
from pathlib import Path

import numpy as np

SHA256 = "6bf2e0f64a1d20169736c2836e3a787b12379fdc08ba87f7d94a7a3d58eeefce"
OUT = Path(__file__).parent / "model.bin"
BLOCKS, HEADS, WIDTH = 12, 3, 192

raw = Path(sys.argv[1]).read_bytes()
if hashlib.sha256(raw).hexdigest() != SHA256:
    sys.exit("This isn't the model.safetensors it was made for.")
size = struct.unpack("<Q", raw[:8])[0]
W = {}
for name, about in json.loads(raw[8 : 8 + size]).items():
    if name != "__metadata__":
        a, b = about["data_offsets"]
        W[name] = np.frombuffer(raw[8 + size + a : 8 + size + b], np.float32).reshape(about["shape"])

parts = []


def matrix(name, columns):
    rows = W[name].reshape(-1, columns)
    scale = np.maximum(np.abs(rows).max(1, keepdims=True) / 127, 1e-12).astype("<f4")
    whole = np.clip(np.round(rows / scale), -127, 127).astype("i1")
    parts.extend([scale.tobytes(), whole.tobytes()])
    W[name] = whole * scale


def values(name):
    parts.append(W[name].astype("<f4").tobytes())


def layer(name, columns):
    matrix(f"{name}.weight", columns)
    values(f"{name}.bias")


def norm(name):
    values(f"{name}.weight")
    values(f"{name}.bias")


layer("patch_embed.proj", 768)
values("cls_token")
matrix("pos_embed", WIDTH)
for i in range(BLOCKS):
    norm(f"blocks.{i}.norm1")
    layer(f"blocks.{i}.attn.qkv", WIDTH)
    layer(f"blocks.{i}.attn.proj", WIDTH)
    norm(f"blocks.{i}.norm2")
    layer(f"blocks.{i}.mlp.fc1", WIDTH)
    layer(f"blocks.{i}.mlp.fc2", 4 * WIDTH)
norm("norm")
layer("head", WIDTH)
OUT.write_bytes(b"".join(parts))
print(OUT.name, OUT.stat().st_size, "bytes")

GELU = np.vectorize(lambda x: x * 0.5 * (1 + erf(x / 2**0.5)), otypes=[np.float64])


def straight(x, name):
    return x @ W[f"{name}.weight"].reshape(-1, x.shape[-1]).T + W[f"{name}.bias"]


def even(x, name):
    x = x - x.mean(-1, keepdims=True)
    return x / np.sqrt((x * x).mean(-1, keepdims=True) + 1e-6) * W[f"{name}.weight"] + W[f"{name}.bias"]


def score(pixels):
    """How sure the packed model is that a 384 x 384 picture (rows, columns, RGB bytes) is NSFW, from 0 to 1."""
    x = pixels.astype(np.float64) / 127.5 - 1
    x = straight(x.reshape(24, 16, 24, 16, 3).transpose(0, 2, 4, 1, 3).reshape(576, 768), "patch_embed.proj")
    x = np.concatenate([W["cls_token"].reshape(1, -1), x]) + W["pos_embed"].reshape(-1, WIDTH)
    for i in range(BLOCKS):
        b = f"blocks.{i}"
        q, k, v = straight(even(x, f"{b}.norm1"), f"{b}.attn.qkv").reshape(577, 3, HEADS, 64).transpose(1, 2, 0, 3)
        a = np.exp(q @ k.transpose(0, 2, 1) / 8)
        a = a / a.sum(-1, keepdims=True) @ v
        x = x + straight(a.transpose(1, 0, 2).reshape(577, WIDTH), f"{b}.attn.proj")
        x = x + straight(GELU(straight(even(x, f"{b}.norm2"), f"{b}.mlp.fc1")), f"{b}.mlp.fc2")
    out = np.exp(straight(even(x, "norm")[0], "head"))
    return out[0] / out.sum()


if __name__ == "__main__":
    # The picture the test makes: every channel climbs at its own pace.
    y, x = np.mgrid[0:384, 0:384]
    picture = np.stack([(x + y) % 256, (2 * x + 60) % 256, (3 * y + 20) % 256], -1).astype(np.uint8)
    print("the test's picture:", round(float(score(picture)), 5))
