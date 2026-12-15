#!/usr/bin/env python3
"""从训练 run 目录的原始产物生成深度分析报告（report-deep.md）。

用法：
    python3 scripts/ai_run_report.py ai-runs/<卡表指纹>/<分支>/<run>
    python3 scripts/ai_run_report.py <run> --out <路径>

只读 run 目录，不依赖 admin-server；分布型统计统一输出
最小 / 中位 / 最大 / 平均，并附自动诊断（塌缩、时代推进、金币利用率、
快照退化、数值异常）。
"""

from __future__ import annotations

import argparse
import json
import sys
from collections import Counter, defaultdict
from pathlib import Path


STAGE_NAMES = {
    "board-pairs": "棋盘对",
    "board-value": "棋盘估值",
    "teacher-demos": "教师演示",
    "behavior-cloning": "行为克隆",
    "bc-gate": "行为克隆门槛",
    "recruit": "单座位构筑",
    "full-game": "八人完整对局",
    "snapshot-eval": "快照评选",
    "eval": "最终评测",
    "report": "报告",
}

ECONOMY_METRICS = [
    ("gold_earned", "收入"),
    ("gold_spent", "支出"),
    ("rerolls", "刷新"),
    ("buys", "购买"),
    ("sells", "出售"),
    ("era_upgrades", "升时代"),
    ("hero_power_uses", "技能"),
    ("damage_dealt", "伤害"),
]


def load_json(path: Path):
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return None


def load_jsonl(path: Path):
    rows = []
    try:
        with path.open(encoding="utf-8") as handle:
            for line in handle:
                line = line.strip()
                if not line:
                    continue
                try:
                    rows.append(json.loads(line))
                except json.JSONDecodeError:
                    continue
    except OSError:
        pass
    return rows


def s4(values):
    """返回 (min, median, max, mean)；空样本返回全 0。"""
    values = sorted(values)
    count = len(values)
    if count == 0:
        return (0.0, 0.0, 0.0, 0.0)
    median = (values[count // 2 - 1] + values[count // 2]) / 2 if count % 2 == 0 else values[count // 2]
    return (values[0], median, values[-1], sum(values) / count)


def f(value, digits=1):
    return f"{value:.{digits}f}"


def count(value):
    return f"{int(value):,}"


def stats_line(values, digits=1):
    low, median, high, mean = s4(values)
    return f"{f(low, digits)} / {f(median, digits)} / {f(high, digits)} / {f(mean, digits)}"


def pct(value):
    return f"{value * 100:.2f}%"


def load_names(run_dir: Path):
    """从仓库内容文件读取 id → 中文名；找不到时回退为 id。"""
    root = run_dir.parents[3] if len(run_dir.parents) > 3 else None
    if root is None:
        return {}
    data = load_json(root / "server/data/current/client-text.json")
    if not data:
        return {}
    locale = data.get("default_locale", "zh-Hans")
    entries = data.get("locales", {}).get(locale, {})
    names = {}
    for key, value in entries.items():
        if key.startswith("card.") and key.endswith(".name"):
            names[key[5:-5]] = value
    return names


def role_of(seat):
    return seat.get("role", "unknown")


def seats(games, role=None):
    for game in games:
        for seat in game.get("seats", []):
            if role is None or role_of(seat) == role:
                yield seat


def placement_stats(game_rows):
    places = [row["placement"] for row in game_rows if row.get("placement") is not None]
    if not places:
        return None
    return {
        "n": len(places),
        "mean": sum(places) / len(places),
        "min": min(places),
        "median": s4(places)[1],
        "max": max(places),
        "win": sum(1 for value in places if value == 1) / len(places),
        "top4": sum(1 for value in places if value <= 4) / len(places),
    }


def hero_rows(games, role=None):
    places = defaultdict(list)
    for seat in seats(games, role):
        hero = seat.get("hero_id")
        if hero and seat.get("placement") is not None:
            places[hero].append(seat["placement"])
    rows = []
    for hero, values in places.items():
        stats = s4(values)
        rows.append(
            {
                "id": hero,
                "games": len(values),
                "min": stats[0],
                "median": stats[1],
                "max": stats[2],
                "mean": stats[3],
                "win": sum(1 for value in values if value == 1) / len(values),
                "top4": sum(1 for value in values if value <= 4) / len(values),
            }
        )
    rows.sort(key=lambda row: (-row["games"], row["mean"]))
    return rows


def champion_rows(games):
    attacks = defaultdict(list)
    healths = defaultdict(list)
    appearances = Counter()
    champions = 0
    for game in games:
        champion = game.get("champion_seat")
        if champion is None:
            continue
        seat = next((item for item in game.get("seats", []) if item.get("seat") == champion), None)
        if seat is None:
            continue
        champions += 1
        for minion in seat.get("board", []):
            card = minion.get("card_id", "unknown")
            appearances[card] += 1
            attacks[card].append(minion.get("attack", 0))
            healths[card].append(minion.get("health", 0))
    rows = []
    for card, hits in appearances.most_common():
        atk = s4(attacks[card])
        hp = s4(healths[card])
        rows.append(
            {
                "id": card,
                "rate": hits / champions if champions else 0.0,
                "attack": atk,
                "health": hp,
            }
        )
    return rows


def economy_rows(games, role):
    values = defaultdict(list)
    utilization = []
    for seat in seats(games, role):
        economy = seat.get("economy") or {}
        for key, _ in ECONOMY_METRICS:
            values[key].append(economy.get(key, 0))
        earned = economy.get("gold_earned", 0)
        spent = economy.get("gold_spent", 0)
        utilization.append(spent / earned if earned else 0.0)
    return values, utilization


def board_values(games, role):
    attacks = []
    healths = []
    for seat in seats(games, role):
        for minion in seat.get("board") or []:
            attacks.append(minion.get("attack", 0))
            healths.append(minion.get("health", 0))
    return attacks, healths


def era_distribution(games, role=None):
    counter = Counter(seat.get("era") for seat in seats(games, role))
    return dict(sorted((key, value) for key, value in counter.items() if key is not None))


def table(headers, rows):
    lines = ["| " + " | ".join(headers) + " |", "| " + " | ".join("---" for _ in headers) + " |"]
    lines.extend("| " + " | ".join(str(cell) for cell in row) + " |" for row in rows)
    return "\n".join(lines)


def duration_minutes(start, end):
    from datetime import datetime

    try:
        a = datetime.strptime(start, "%Y-%m-%d %H:%M:%S")
        b = datetime.strptime(end, "%Y-%m-%d %H:%M:%S")
    except (TypeError, ValueError):
        return None
    return int((b - a).total_seconds() // 60)


def format_minutes(minutes):
    if minutes is None:
        return "-"
    if minutes < 60:
        return f"{minutes}m"
    return f"{minutes // 60}h{minutes % 60:02d}m"


def eval_checkpoints(eval_data):
    if not isinstance(eval_data, dict):
        return []
    return [item for item in eval_data.get("checkpoints", []) if isinstance(item, dict)]


def checkpoint_name(path):
    parent = Path(path).parent.name if path else ""
    return "final" if parent == "full-game" else parent


def main():
    parser = argparse.ArgumentParser(description="生成训练 run 的深度分析报告")
    parser.add_argument("run_dir", help="run 目录，例如 output/ai-runs/develop/run-20261213-054734")
    parser.add_argument("--out", help="输出路径；默认 <run>/report-deep.md")
    args = parser.parse_args()

    run_dir = Path(args.run_dir).resolve()
    if not run_dir.is_dir():
        print(f"run 目录不存在：{run_dir}", file=sys.stderr)
        return 2

    names = load_names(run_dir)
    name = lambda key: names.get(key, key)

    meta = load_json(run_dir / "run-meta.json") or {}
    params = meta.get("params", {})
    stages = []
    stages_dir = run_dir / "stages"
    if stages_dir.is_dir():
        for path in sorted(stages_dir.glob("*.json")):
            data = load_json(path)
            if data:
                stages.append(data)
    order = {key: index for index, key in enumerate(STAGE_NAMES)}
    stages.sort(key=lambda item: order.get(item.get("stage", ""), 99))

    metrics = load_jsonl(run_dir / "full-game/run/metrics.jsonl")
    train_games = load_jsonl(run_dir / "full-game/train-games.jsonl")
    eval_games = load_jsonl(run_dir / "full-game/eval-games.jsonl")
    snapshot_games = load_jsonl(run_dir / "full-game/snapshots/eval-games.jsonl")
    eval_data = load_json(run_dir / "full-game/eval.json")
    snapshot_eval = load_json(run_dir / "full-game/snapshots/eval.json")
    full_manifest = load_json(run_dir / "full-game/manifest.json") or {}
    board_value = load_json(run_dir / "board-value/board-value.json") or {}
    behavior = load_json(run_dir / "behavior-cloning/behavior-cloning.json") or {}
    recruit = load_json(run_dir / "recruit/eval.json") or {}

    learner_train = list(seats(train_games, "learner"))
    learner_eval = list(seats(eval_games, "learner"))
    league_train = list(seats(train_games, "league"))
    anchor_eval = list(seats(eval_games, "anchor"))
    learner_places = placement_stats(learner_train) or {}
    league_places = placement_stats(league_train) or {}
    learner_eval_places = placement_stats(learner_eval) or {}

    parts = []
    parts.append(f"# 训练报告：{meta.get('run_id', run_dir.name)}（深度分析）\n")
    parts.append("> 由 `scripts/ai_run_report.py` 从 run 原始产物生成；分布型统计统一为 **最小 / 中位 / 最大 / 平均**。\n")

    # 一、运行概览
    parts.append("## 一、运行概览\n")
    parts.append(
        table(
            ["项目", "数值"],
            [
                ("分支", f"`{meta.get('branch', '-')}`"),
                ("提交", f"`{meta.get('commit', '-')}`"),
                ("开始时间", meta.get("created_at", "-")),
                ("训练局数", f"{params.get('full_game_episodes', '-')}（明细 {len(train_games)} 局）"),
                ("PPO 更新", f"{len(metrics)} 轮"),
                ("决策数", count(full_manifest.get("transitions", 0))),
                ("快照数", len({game.get("checkpoint") for game in snapshot_games if game.get("checkpoint")})),
                ("训练学习方名次", f"{stats_line([seat['placement'] for seat in learner_train if seat.get('placement')])}"),
                ("评测学习方名次", f"{stats_line([seat['placement'] for seat in learner_eval if seat.get('placement')])}"),
            ],
        )
    )
    parts.append("")
    if learner_places:
        parts.append(
            f"训练学习方：吃鸡 {pct(learner_places['win'])}，前四 {pct(learner_places['top4'])}；"
            f"联赛：名次 {stats_line([seat['placement'] for seat in league_train if seat.get('placement')])}。\n"
        )
    if learner_eval_places:
        parts.append(
            f"评测学习方：吃鸡 {pct(learner_eval_places['win'])}，前四 {pct(learner_eval_places['top4'])}。\n"
        )

    # 二、阶段
    parts.append("## 二、阶段\n")
    stage_rows = []
    for stage in stages:
        minutes = duration_minutes(stage.get("started_at"), stage.get("ended_at"))
        stage_rows.append(
            (
                STAGE_NAMES.get(stage.get("stage"), stage.get("stage")),
                stage.get("status", "-"),
                format_minutes(minutes),
                (stage.get("note") or "-"),
            )
        )
    parts.append(table(["阶段", "状态", "耗时", "备注"], stage_rows))
    parts.append("")

    # 三、棋盘估值、行为克隆与构筑
    parts.append("## 三、上游环节\n")
    upstream = []
    if board_value:
        upstream.append(
            (
                "棋盘估值",
                f"训练对 {count(board_value.get('train_pairs', 0))}，held-out {count(board_value.get('held_out_pairs', 0))}；"
                f"早停 {board_value.get('early_stopped')}，best step {board_value.get('best_step')}，"
                f"loss {f(board_value.get('final_held_out_loss', 0), 3)}，Brier {f(board_value.get('brier', 0), 4)}，"
                f"ECE {f(board_value.get('ece', 0), 4)}",
            )
        )
    if behavior:
        upstream.append(
            (
                "行为克隆",
                f"样本 {count(behavior.get('samples', 0))}，{behavior.get('epochs')} epoch（best {behavior.get('best_epoch')}）；"
                f"top-1 {pct(behavior.get('top1_accuracy', 0))}，类型 {pct(behavior.get('kind_accuracy', 0))}，"
                f"随机基线 {pct(behavior.get('random_baseline', 0))}",
            )
        )
    if recruit:
        upstream.append(
            (
                "单座位构筑",
                f"{recruit.get('games')} 局评测，胜率 {pct(recruit.get('win_rate', 0))}，"
                f"平均分差 {f(recruit.get('mean_margin', 0), 3)}，训练/评测种子无重叠 "
                f"{not recruit.get('train_eval_overlap', False)}",
            )
        )
    if upstream:
        parts.append(table(["环节", "结果"], upstream))
        parts.append("")

    # 四、训练动态
    parts.append("## 四、训练动态\n")
    curve_keys = [
        ("entropy", "熵"),
        ("rank_advantage", "名次优势"),
        ("grad_norm", "梯度范数"),
        ("decision_count", "决策数/轮"),
        ("opponent_rank_spread", "对手名次离散度"),
    ]
    curve_rows = []
    for key, label in curve_keys:
        values = [row[key] for row in metrics if row.get(key) is not None]
        if values:
            curve_rows.append((label, stats_line(values, 2)))
    if curve_rows:
        parts.append(table(["曲线（最小 / 中位 / 最大 / 平均）", "数值"], curve_rows))
    skipped = sum(row.get("skipped_updates") or 0 for row in metrics)
    nan = sum(row.get("nan_count") or 0 for row in metrics)
    max_truncation = max((row.get("truncation_rate") or 0.0) for row in metrics) if metrics else 0.0
    if metrics:
        parts.append(
            f"\n跳过更新 {int(skipped)}/{len(metrics)} 轮，NaN {int(nan)}，最大截断率 {f(max_truncation, 3)}；"
            f"学习率 {f(metrics[0].get('lr', 0), 6)} → {f(metrics[-1].get('lr', 0), 6)}（首尾）。\n"
        )
    else:
        parts.append("\n没有训练曲线 metrics.jsonl。\n")

    # 五、最终评测
    parts.append("## 五、最终评测\n")
    eval_rows = []
    primary = None
    for checkpoint in eval_checkpoints(eval_data):
        report = checkpoint.get("report") or {}
        rows = report.get("anchors") or []
        for anchor in rows:
            eval_rows.append(
                (
                    anchor.get("anchor", "-"),
                    anchor.get("games", 0),
                    f(anchor.get("mean", 0), 2),
                    f(anchor.get("advantage", 0), 2),
                    f"±{f(anchor.get('advantage_ci95', 0), 2)}",
                    f"{anchor.get('wins', 0)}/{anchor.get('losses', 0)}",
                    anchor.get("truncated", 0),
                )
            )
        if primary is None:
            primary = report
    if eval_rows:
        parts.append(table(["锚点", "局数", "锚点名次", "优势", "95% 区间", "胜/负", "截断"], eval_rows))
        parts.append("")
    if primary:
        parts.append(
            f"验收检查点 `{checkpoint_name((eval_checkpoints(eval_data) or [{}])[0].get('path', ''))}`；"
            f"主锚点 {primary.get('primary_anchor')}：{primary.get('primary_games')} 局；"
            f"学习方平均名次 {f(primary.get('mean_placement', 0), 2)}，"
            f"吃鸡 {pct(primary.get('win_rate', 0))}，前四 {pct(primary.get('top4_rate', 0))}。\n"
        )
        distribution = primary.get("placement_distribution") or {}
        if distribution:
            parts.append("名次分布：" + "，".join(f"{key} 名 {value}" for key, value in sorted(distribution.items(), key=lambda item: int(item[0]))) + "。\n")

    # 六、快照评选
    parts.append("## 六、快照评选\n")
    snapshot_rows = []
    best_checkpoint = None
    best_advantage = float("-inf")
    final_row = None
    for checkpoint in eval_checkpoints(snapshot_eval):
        report = checkpoint.get("report") or {}
        label = checkpoint_name(checkpoint.get("path", ""))
        if report.get("advantage", float("-inf")) > best_advantage:
            best_advantage = report.get("advantage", 0)
            best_checkpoint = label
        row = (
            label,
            f(report.get("mean_placement", 0), 2),
            f(report.get("advantage", 0), 2),
            f"±{f(report.get('advantage_ci95', 0), 2)}",
            pct(report.get("win_rate", 0)),
            pct(report.get("top4_rate", 0)),
        )
        if label == "final":
            final_row = report
        snapshot_rows.append(row)
    if snapshot_rows:
        snapshot_rows = [
            (f"★ {row[0]}" if row[0] == best_checkpoint else row[0], *row[1:]) for row in snapshot_rows
        ]
        parts.append(table(["快照", "平均名次", "优势", "95% 区间", "吃鸡", "前四"], snapshot_rows))
        parts.append(f"\n最佳检查点：`{best_checkpoint}`。\n")
        if final_row:
            parts.append(
                f"训练终点 final：平均名次 {f(final_row.get('mean_placement', 0), 2)}，"
                f"优势 {f(final_row.get('advantage', 0), 2)} ±{f(final_row.get('advantage_ci95', 0), 2)}。\n"
            )

    # 七、训练对局画像
    parts.append("## 七、训练对局画像\n")
    role_rows = []
    for role in ("learner", "league"):
        places = [seat["placement"] for seat in seats(train_games, role) if seat.get("placement") is not None]
        if not places:
            continue
        values = s4(places)
        role_rows.append(
            (
                role,
                len(places),
                f"{int(values[0])} / {f(values[1], 1)} / {int(values[2])} / {f(values[3], 2)}",
                pct(sum(1 for value in places if value == 1) / len(places)),
                pct(sum(1 for value in places if value <= 4) / len(places)),
            )
        )
    if role_rows:
        parts.append(table(["角色", "座位数", "名次（最小/中位/最大/平均）", "吃鸡", "前四"], role_rows))
        parts.append("")
    for role, label in (("learner", "学习方"), ("league", "联赛")):
        values, utilization = economy_rows(train_games, role)
        if not values:
            continue
        rows = [(name, stats_line(values[key])) for key, name in ECONOMY_METRICS]
        rows.append(("金币利用率", stats_line(utilization, 2)))
        parts.append(f"**{label}经济（最小 / 中位 / 最大 / 平均）**\n")
        parts.append(table(["指标", "数值"], rows))
        parts.append("")
    heroes = hero_rows(train_games)
    if heroes:
        parts.append("**英雄名次（全座位，按局数前 10）**\n")
        parts.append(
            table(
                ["英雄", "局数", "名次最小", "名次中位", "名次最大", "平均名次"],
                [
                    (name(row["id"]), row["games"], int(row["min"]), f(row["median"], 1), int(row["max"]), f(row["mean"], 2))
                    for row in heroes[:10]
                ],
            )
        )
        parts.append("")
    learner_heroes = hero_rows(train_games, "learner")
    if learner_heroes:
        parts.append("**学习方常用英雄（局数 / 名次最小·中位·最大·平均）**\n")
        parts.append(
            "，".join(
                f"{name(row['id'])} {row['games']} / {int(row['min'])}·{f(row['median'], 1)}·{int(row['max'])}·{f(row['mean'], 2)}"
                for row in learner_heroes[:8]
            )
        )
        parts.append("")
    champions = champion_rows(train_games)
    if champions:
        parts.append("**冠军随从（按出现率前 10；攻击/生命为 最小/中位/最大/平均）**\n")
        parts.append(
            table(
                ["随从", "出现率", "攻击", "生命"],
                [
                    (
                        name(row["id"]),
                        pct(row["rate"]),
                        stats_line(row["attack"]),
                        stats_line(row["health"]),
                    )
                    for row in champions[:10]
                ],
            )
        )
        parts.append("")
    board_rows = []
    for role, label in (("learner", "学习方"), ("league", "联赛")):
        attacks, healths = board_values(train_games, role)
        if attacks:
            board_rows.append((f"训练·{label}", stats_line(attacks), stats_line(healths)))
    if board_rows:
        parts.append(table(["范围", "攻击（最小/中位/最大/平均）", "生命"], board_rows))
        parts.append("")
    eras = era_distribution(train_games, "learner")
    if eras:
        parts.append("训练学习方终局时代：" + "，".join(f"时代 {key} {value} 座" for key, value in eras.items()) + "。\n")

    # 八、评测对局画像
    parts.append("## 八、评测对局画像\n")
    anchor_rows = []
    for anchor in ("heuristic", "weak_greedy"):
        places = [
            seat["placement"]
            for game in eval_games
            if game.get("anchor") == anchor
            for seat in game.get("seats", [])
            if seat.get("role") == "learner" and seat.get("placement") is not None
        ]
        if not places:
            continue
        values = s4(places)
        anchor_rows.append(
            (
                anchor,
                len(places),
                f"{int(values[0])} / {f(values[1], 1)} / {int(values[2])} / {f(values[3], 2)}",
                pct(sum(1 for value in places if value == 1) / len(places)),
                pct(sum(1 for value in places if value <= 4) / len(places)),
            )
        )
    if anchor_rows:
        parts.append(table(["锚点", "局数", "学习方名次（最小/中位/最大/平均）", "吃鸡", "前四"], anchor_rows))
        parts.append("")
    eval_board_rows = []
    for role, label in (("learner", "学习方"), ("anchor", "锚点")):
        attacks, healths = board_values(eval_games, role)
        if attacks:
            eval_board_rows.append((f"评测·{label}", stats_line(attacks), stats_line(healths)))
    if eval_board_rows:
        parts.append(table(["范围", "攻击（最小/中位/最大/平均）", "生命"], eval_board_rows))
        parts.append("")
    eval_heroes = hero_rows(eval_games)
    if eval_heroes:
        parts.append("**评测英雄强度（全座位，局数前 8）**\n")
        parts.append(
            "，".join(
                f"{name(row['id'])} {row['games']} / {int(row['min'])}·{f(row['median'], 1)}·{int(row['max'])}·{f(row['mean'], 2)}"
                for row in eval_heroes[:8]
            )
        )
        parts.append("")
    eval_champions = champion_rows(eval_games)
    if eval_champions:
        parts.append("**评测冠军随从（按出现率前 8）**\n")
        parts.append(
            table(
                ["随从", "出现率", "攻击", "生命"],
                [
                    (name(row["id"]), pct(row["rate"]), stats_line(row["attack"]), stats_line(row["health"]))
                    for row in eval_champions[:8]
                ],
            )
        )
        parts.append("")
    eras = era_distribution(eval_games, "learner")
    if eras:
        parts.append("评测学习方终局时代：" + "，".join(f"时代 {key} {value} 座" for key, value in eras.items()) + "。\n")

    # 九、数据质量
    parts.append("## 九、数据质量\n")
    truncated_games = sum(1 for game in eval_games if game.get("truncated"))
    parts.append(
        f"- 训练明细 {len(train_games)} 局，评测 {len(eval_games)} 局，快照评测 {len(snapshot_games)} 局。\n"
        f"- 截断局 {truncated_games}；训练明细坏行按 JSON 解析跳过。\n"
        f"- 训练对局回合：" + (f"{min(game['turn'] for game in train_games)}–{max(game['turn'] for game in train_games)}" if train_games else "-") + "；"
        f"评测回合：" + (f"{min(game['turn'] for game in eval_games)}–{max(game['turn'] for game in eval_games)}" if eval_games else "-") + "。\n"
    )

    # 十、自动诊断
    checks = []
    if metrics:
        level = "失败" if nan > 0 else ("注意" if skipped > 0 or max_truncation > 0 else "通过")
        checks.append(("训练健康", level, f"跳过更新 {int(skipped)}/{len(metrics)} 轮，NaN {int(nan)}，最大截断率 {f(max_truncation, 3)}"))
    else:
        checks.append(("训练健康", "注意", "没有训练曲线 metrics.jsonl"))
    if learner_eval:
        rerolls = [seat.get("economy", {}).get("rerolls", 0) for seat in learner_eval]
        sells = [seat.get("economy", {}).get("sells", 0) for seat in learner_eval]
        upgrades = [seat.get("economy", {}).get("era_upgrades", 0) for seat in learner_eval]
        medians = (s4(rerolls)[1], s4(sells)[1], s4(upgrades)[1])
        level = "失败" if all(value == 0 for value in medians) else ("注意" if any(value == 0 for value in medians) else "通过")
        checks.append(("经济动作", level, f"刷新中位 {f(medians[0])}，出售中位 {f(medians[1])}，升时代中位 {f(medians[2])}"))
        utilization = []
        for seat in learner_eval:
            economy = seat.get("economy") or {}
            earned = economy.get("gold_earned", 0)
            utilization.append(economy.get("gold_spent", 0) / earned if earned else 0.0)
        utilization_mean = s4(utilization)[3]
        level = "失败" if utilization_mean < 0.6 else ("注意" if utilization_mean < 0.8 else "通过")
        checks.append(("金币利用率", level, f"支出/收入 {f(utilization_mean, 2)}"))
        upgrade_total = sum(upgrades)
        max_era = max((seat.get("era", 0) for seat in learner_eval), default=0)
        level = "失败" if upgrade_total == 0 and max_era <= 1 else "通过"
        checks.append(("时代推进", level, f"学习方升时代 {upgrade_total} 次，终局最高时代 {max_era}"))
        max_attack = max(
            (minion.get("attack", 0) for game in eval_games for seat in game.get("seats", []) for minion in seat.get("board") or []),
            default=0,
        )
        checks.append(("数值异常", "注意" if max_attack > 1_000_000 else "通过", f"全座位最大攻击 {count(max_attack)}"))
    else:
        checks.append(("评测明细", "注意", "没有 eval-games.jsonl，经济与时代检查跳过"))
    if final_row:
        drop = best_advantage - final_row.get("advantage", 0)
        checks.append(("后期退化", "注意" if drop > 0.15 else "通过", f"最优 {best_checkpoint} {f(best_advantage, 2)}，final {f(final_row.get('advantage', 0), 2)}"))
    if primary:
        lower = primary.get("advantage", 0) - primary.get("advantage_ci95", 0)
        checks.append(("验收优势", "注意" if lower <= 0 else "通过", f"{primary.get('primary_anchor')} 优势 {f(primary.get('advantage', 0), 2)} ±{f(primary.get('advantage_ci95', 0), 2)}"))
    parts.append("## 十、自动诊断\n")
    parts.append(table(["检查", "结果", "说明"], checks))
    parts.append("")

    # 十一、解读
    parts.append("## 十一、解读\n")
    notes = []
    levels = {name: level for name, level, _ in checks}
    if levels.get("时代推进") == "失败":
        notes.append("- 学习方从未升时代：所有评测局停在时代 1。先确认升级动作在观测与动作空间里可达、奖励是否覆盖，再考虑训练强度。")
    if levels.get("经济动作") == "失败":
        notes.append("- 刷新、出售、升时代中位同时为 0：这是策略塌缩，不是均值被个别局拉低；优先查奖励塑形与价值头对低频动作的估计。")
    if levels.get("金币利用率") in ("失败", "注意"):
        notes.append("- 金币利用率偏低：每局收入中位与支出中位差距大，经济动作被放弃时名次仍能维持，说明奖励对经济操作不敏感。")
    if levels.get("后期退化") == "注意":
        notes.append("- 训练后期退化：最佳检查点早于终点，验收与部署应使用 best，而不是训练终点。")
    if levels.get("数值异常") == "注意":
        notes.append("- 棋盘出现百万级攻击/生命：先确认是规则允许的指数成长还是数值溢出，异常值会污染均值与奖励。")
    if primary and primary.get("advantage", 0) - primary.get("advantage_ci95", 0) > 0:
        notes.append("- 主锚点优势区间不含 0，验收结论成立；对强锚点仍以“少垫底”为主，不是稳定吃鸡。")
    if not notes:
        notes.append("- 自动诊断未命中已知问题模式。")
    parts.append("\n".join(notes) + "\n")

    text = "\n".join(parts)
    out = Path(args.out) if args.out else run_dir / "report-deep.md"
    out.write_text(text, encoding="utf-8")
    print(f"写入 {out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
