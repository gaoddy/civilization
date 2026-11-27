"""读 Rust 导出的 golden 夹具,用 MLX 前向重算期望值。

只重写 `expected.json`;`fixture.json` 与 `fixture.safetensors` 由
`ai-train golden-export` 生成。用法：

    python train/gen_golden.py --fixture server/crates/ai-model/tests/golden
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path
from typing import Any, cast

import mlx.core as mx

# 直接以脚本方式运行时 sys.path[0] 是 train/,补上仓库根才能 `import train.model`。
_REPO_ROOT = Path(__file__).resolve().parents[1]
if str(_REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(_REPO_ROOT))

from train.model import (  # noqa: E402
    ModelConfig,
    Policy,
    forward_scored,
    load_safetensors,
)


def write_expected(fixture_dir: Path) -> None:
    meta: dict[str, Any] = json.loads((fixture_dir / "fixture.json").read_text(encoding="utf-8"))
    cfg = ModelConfig(**meta["cfg"])
    model = Policy(cfg)
    load_safetensors(model, fixture_dir / "fixture.safetensors")
    out = forward_scored(
        model,
        mx.array(meta["obs"]),
        mx.array(meta["features"]),
        meta["cards"],
        meta["heroes"],
        meta["skills"],
        meta["targets"],
        meta["kinds"],
    )
    logits = [float(value) for value in cast(list[float], out["logits"].tolist())]
    kind_logits = [float(value) for value in cast(list[float], out["kind_logits"].tolist())]
    group_logits = [float(value) for value in cast(list[float], out["group_logits"].tolist())]
    # 裁决 R12：Rust 侧按 f32 标量比较,这里把 `(1,)` 解包成单个数字。
    value = float(cast(float, out["value"].reshape((-1,))[0].item()))

    # 选英雄整批：同一观测、全 kind=14, 必须命中 `hero_head.*` 独立头。
    hero: dict[str, Any] = meta["hero"]
    hero_out = forward_scored(
        model,
        mx.array(meta["obs"]),
        mx.array(hero["features"]),
        hero["cards"],
        hero["heroes"],
        hero["skills"],
        hero["targets"],
        hero["kinds"],
    )
    if int(hero_out["kind_logits"].size) != 0 or int(hero_out["group_logits"].size) != 0:
        raise ValueError("选英雄批次未命中英雄头：kind_logits/group_logits 应为空")
    hero_logits = [
        float(value)
        for value in cast(list[float], hero_out["logits"].tolist())
    ]

    expected: dict[str, object] = {
        "logits": logits,
        "kind_logits": kind_logits,
        "group_logits": group_logits,
        "value": value,
        "hero_logits": hero_logits,
        "producer": "mlx",
    }
    target = fixture_dir / "expected.json"
    target.write_text(json.dumps(expected, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(
        f"写入 {target}：{len(logits)} 个通用候选 logit、"
        f"{len(hero_logits)} 个选英雄 logit,"
        f"设备 {mx.default_device()},value {value:.6f}"
    )


def main() -> None:
    parser = argparse.ArgumentParser(description="用 MLX 重算 golden 期望值")
    parser.add_argument("--fixture", type=Path, required=True, help="fixture.json 所在目录")
    args = parser.parse_args()
    write_expected(args.fixture)


if __name__ == "__main__":
    main()
