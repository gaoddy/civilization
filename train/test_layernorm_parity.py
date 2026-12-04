"""Python-Rust LayerNorm 对照测试。

验证 Rust 推理端的 layer_norm 实现与 MLX 的 nn.LayerNorm 数值一致。
"""
import subprocess
import tempfile
from pathlib import Path

import mlx.core as mx
import mlx.nn as nn
import numpy as np


def python_layernorm(x: mx.array, gamma: mx.array, beta: mx.array, eps: float = 1e-5) -> mx.array:
    """Python 参考实现, 与 nn.LayerNorm 等价."""
    mean = mx.mean(x)
    variance = mx.mean((x - mean) ** 2)
    normalized = (x - mean) / mx.sqrt(variance + eps)
    return normalized * gamma + beta


def rust_layernorm(x: np.ndarray, gamma: np.ndarray, beta: np.ndarray) -> np.ndarray:
    """调用 Rust 实现并返回结果。"""
    # 创建临时目录
    with tempfile.TemporaryDirectory() as tmpdir:
        tmpdir = Path(tmpdir)

        # 写入输入数据
        np.save(tmpdir / "x.npy", x)
        np.save(tmpdir / "gamma.npy", gamma)
        np.save(tmpdir / "beta.npy", beta)

        # 调用 Rust 测试程序
        result = subprocess.run(
            ["cargo", "run", "--release", "--bin", "test-layernorm", "--", str(tmpdir)],
            cwd="server",
            capture_output=True,
            text=True,
        )

        if result.returncode != 0:
            raise RuntimeError(f"Rust 调用失败：{result.stderr}")

        # 读取输出
        output = np.load(tmpdir / "output.npy")
        return output


def test_layernorm_basic():
    """基础测试：512 维向量。"""
    hidden = 512
    x = mx.random.normal((hidden,))
    gamma = mx.ones((hidden,))
    beta = mx.zeros((hidden,))

    # Python 参考
    py_out = python_layernorm(x, gamma, beta)

    # Rust 实现
    rust_out = rust_layernorm(np.array(x), np.array(gamma), np.array(beta))

    # 对比
    diff = np.abs(np.array(py_out) - rust_out)
    max_diff = diff.max()

    print(f"基础测试：max_diff = {max_diff:.2e}")
    assert max_diff < 1e-5, f"误差过大：{max_diff}"


def test_layernorm_with_scale():
    """测试带缩放的情况。"""
    hidden = 512
    x = mx.random.normal((hidden,)) * 10.0
    gamma = mx.random.uniform(0.5, 1.5, (hidden,))
    beta = mx.random.uniform(-1.0, 1.0, (hidden,))

    # Python 参考
    py_out = python_layernorm(x, gamma, beta)

    # Rust 实现
    rust_out = rust_layernorm(np.array(x), np.array(gamma), np.array(beta))

    # 对比
    diff = np.abs(np.array(py_out) - rust_out)
    max_diff = diff.max()

    print(f"缩放测试：max_diff = {max_diff:.2e}")
    assert max_diff < 1e-5, f"误差过大：{max_diff}"


def test_layernorm_mlx_reference():
    """对比 MLX nn.LayerNorm 官方实现。"""
    hidden = 512
    x = mx.random.normal((hidden,))

    # MLX 官方
    ln = nn.LayerNorm(hidden)
    mlx_out = ln(x)

    # Python 参考
    py_out = python_layernorm(x, ln.weight, ln.bias)

    # Rust 实现
    rust_out = rust_layernorm(np.array(x), np.array(ln.weight), np.array(ln.bias))

    # 对比 Python vs MLX
    diff_mlx = np.abs(np.array(py_out) - np.array(mlx_out))
    print(f"Python vs MLX：max_diff = {diff_mlx.max():.2e}")

    # 对比 Rust vs MLX
    diff_rust = np.abs(rust_out - np.array(mlx_out))
    print(f"Rust vs MLX：max_diff = {diff_rust.max():.2e}")

    assert diff_rust.max() < 1e-5, f"Rust 误差过大：{diff_rust.max()}"


if __name__ == "__main__":
    print("开始 LayerNorm 对照测试...")
    test_layernorm_basic()
    test_layernorm_with_scale()
    test_layernorm_mlx_reference()
    print("✓ 所有测试通过")
