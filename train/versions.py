"""训练环境版本闸门：与设计文档 R15 的锁定版本逐项比对。"""

import sys

import mlx.core as mx
import numpy as np
import safetensors

EXPECTED = {
    "python": "3.13.12",
    "mlx": "0.32.5",
    "numpy": "2.5.5",
    "safetensors": "0.8.0",
}


def installed() -> dict[str, str]:
    return {
        "python": ".".join(map(str, sys.version_info[:3])),
        "mlx": mx.__version__,  # ty: ignore[missing-attribute]  # pyi 未声明但运行时存在
        "numpy": np.__version__,
        "safetensors": safetensors.__version__,
    }


def expect_versions() -> None:
    actual = installed()
    wrong = {k: (v, actual.get(k)) for k, v in EXPECTED.items() if actual.get(k) != v}
    if wrong:
        raise RuntimeError(f"训练环境版本不符：{wrong}")
