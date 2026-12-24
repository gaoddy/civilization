#!/usr/bin/env python3
"""从 v0.1 实体文档生成卡牌、技能与经济配置数据。

只读 docs/current/product 下的实体文档与数值系统文档，输出确定性 JSON
到 server/data/current/。front matter 解析复用 scripts/validate_docs.py，不重复实现。
输出使用 ensure_ascii=False、indent=2、sort_keys=True，并以换行结尾。
"""

import argparse
import json
import pathlib
import re
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))

import validate_docs
import audit_effects
import skill_templates

ROOT = pathlib.Path(__file__).resolve().parent.parent
DEFAULT_OUTPUT = ROOT / "server" / "data" / "current"
FILES = ("cards.json", "heroes.json", "skills.json", "config.json", "taxonomy.json")

# 产品基线常量；来源 docs/current/product/systems/economy-and-numbers.md
# 与 rules/ 下的核心规则（生命、槽位、回合上限、伤害上下限）。
CONFIG = {
    "initial_hp": 40,
    "board_slots": 7,
    "hand_slots": 10,
    "shop_slots": 6,
    "turn_limit": 20,
    "damage_cap": 15,
    "damage_floor": 1,
    "era_costs": [4, 5, 6, 7, 8, 9],
    "pool_counts": [15, 15, 13, 11, 9, 7, 5],
    "shop_weights": [
        [100, 0, 0, 0, 0, 0, 0],
        [70, 30, 0, 0, 0, 0, 0],
        [50, 35, 15, 0, 0, 0, 0],
        [30, 35, 25, 10, 0, 0, 0],
        [20, 25, 25, 20, 10, 0, 0],
        [10, 15, 25, 25, 15, 10, 0],
        [5, 10, 15, 20, 20, 18, 12],
    ],
    "gold_curve": [3, 3, 4, 5, 6, 7, 8, 9, 10, 10,
                   10, 10, 10, 10, 10, 10, 10, 10, 10, 10],
    "shop_strategy": "most_relevant",
}


def dumps(value):
    """确定性 JSON 文本：UTF-8 原文、两空格缩进、键排序、末尾换行。"""
    return json.dumps(value, ensure_ascii=False, indent=2, sort_keys=True) + "\n"


def load_docs(content, kind):
    """按给定内容根读取实体文档并校验文件名与 id 一致；按 id 排序。"""
    docs = []
    for path in sorted((content / "entities" / kind).glob("*.md")):
        if path.name == "README.md":
            continue
        doc = validate_docs.parse_front_matter(path)
        if path.stem != doc["id"]:
            raise ValueError(f"{path.name}: 文件名与 id {doc['id']!r} 不一致")
        docs.append(doc)
    return sorted(docs, key=lambda doc: doc["id"])


TRIGGER_JSON = {
    "OnPlay": "on_play",
    "OnPlayEffect": "on_play_effect",
    "OnUse": "on_use",
    "OnActivate": "on_activate",
    "OnTurnStart": "on_turn_start",
    "OnFirstRefresh": "on_first_refresh",
    "OnCombatStart": "on_combat_start",
    "OnAttack": "on_attack",
    "OnDealDamage": "on_deal_damage",
    "OnKill": "on_kill",
    "OnAllyKill": "on_ally_kill",
    "OnDeath": "on_death",
    "OnFriendlyDeath": "on_friendly_death",
    "OnEnemyDeath": "on_enemy_death",
    "OnAllySummon": "on_ally_summon",
    "OnAllyGrowth": "on_ally_growth",
    "OnAllyEvolve": "on_ally_evolve",
    "OnUpgradeEra": "on_upgrade_era",
    "OnBuy": "on_buy",
    "OnSell": "on_sell",
    "OnCombatWin": "on_combat_win",
    "OnCombatLoss": "on_combat_loss",
    "Aura": "aura",
    "ConditionalAura": "conditional_aura",
}

OP_JSON = {
    "Growth": "growth",
    "ModifyStats": "modify_stats",
    "GrantKeyword": "grant_keyword",
    "RemoveKeyword": "remove_keyword",
    "RemoveGrowth": "remove_growth",
    "RemovePermanent": "remove_permanent",
    "Eliminate": "eliminate",
    "Entangle": "entangle",
    "QuantumChain": "quantum_chain",
    "CannotAttack": "cannot_attack",
    "Silence": "silence",
    "Freeze": "freeze",
    "Banish": "banish",
    "Cleanse": "cleanse",
    "DealDamage": "deal_damage",
    "Summon": "summon",
    "Copy": "copy",
    "Discover": "discover",
    "RefreshShop": "refresh_shop",
    "AddShopSlot": "add_shop_slot",
    "GainMinion": "gain_minion",
    "GrantMinion": "grant_minion",
    "Decompose": "decompose",
    "Mimic": "mimic",
    "Devour": "devour",
    "Detonate": "detonate",
    "Convert": "convert",
    "Revive": "revive",
    "Recall": "recall",
    "Salvage": "salvage",
    "Latent": "latent",
    "SevenVoyages": "seven_voyages",
    "GainGold": "gain_gold",
    "GrantNextTurnGold": "grant_next_turn_gold",
    "IncreaseGoldCap": "increase_gold_cap",
    "StealGold": "steal_gold",
    "TakeLoan": "take_loan",
    "HpForGold": "hp_for_gold",
    "SacrificeForGold": "sacrifice_for_gold",
    "DrainAllGold": "drain_all_gold",
    "RandomGoldTransfer": "random_gold_transfer",
    "RefundSpentGold": "refund_spent_gold",
    "ChainSpread": "chain_spread",
}

# timesIf 的键与取值域；与 validate_docs.FILTER_KEYS / check_filter_value 一致。
TIMES_IF_KEYS = validate_docs.FILTER_KEYS
CATEGORY_KINDS = validate_docs.CATEGORY_KINDS

PICK_JSON = {
    "single": "single",
    "all": "all",
    "random": "random",
    "leftmost": "leftmost",
    "leftmost+adjacent": "leftmost_adjacent",
    "topAttack": "top_attack",
    "topHealth": "top_health",
    "lowestAttack": "lowest_attack",
    "tiedAttackKeywordDiff": "tied_attack_keyword_diff",
    "adjacent": "adjacent",
    "chain": "chain",
}

COMPARE_JSON = (
    (">=", "ge"),
    ("<=", "le"),
    ("==", "eq"),
    (">", "gt"),
    ("<", "lt"),
)


def _json_selector(selector):
    """把选择器 DSL 转成 self / target / side 对象。"""
    if selector == "self":
        return {"kind": "self"}
    if selector == "target":
        return {"kind": "target"}
    parts = selector.split(":")
    filters = []
    for segment in parts[2:]:
        if not segment:
            continue
        key, value = segment.split("=", 1)
        exclude = key.startswith("!")
        if exclude:
            key = key[1:]
        filter_obj = {"key": key, "value": value}
        if exclude:
            filter_obj["exclude"] = True
        filters.append(filter_obj)
    if parts[0] == "target":
        return {
            "kind": "target",
            "zone": parts[1],
            "filters": filters,
        }
    return {
        "kind": "side",
        "side": parts[0],
        "pick": PICK_JSON[parts[1]],
        "filters": filters,
    }


def _json_condition(value):
    """把 `count:<side>:<key>=<value>:<cmp><n>` 转成结构化条件。"""
    rest = value[len("count:"):]
    side, filter_segment, compare_segment = rest.split(":")
    key, filter_value = filter_segment.split("=", 1)
    for prefix, name in COMPARE_JSON:
        if compare_segment.startswith(prefix):
            return {
                "side": side,
                "filter": {"key": key, "value": filter_value},
                "compare": name,
                "count": int(compare_segment[len(prefix):]),
            }
    raise ValueError(f"condition 无法解析: {value!r}")


def _json_keyword(value, params):
    """把 `keyword=繁衍 2` / `keyword=传染,value=1` 归一化为具名对象。"""
    words = value.split()
    base = words[0]
    layer = int(words[1]) if len(words) > 1 else None
    if layer is None and "value" in params:
        layer = int(params["value"])
    result = {"keyword": base}
    if layer is not None:
        result["value"] = layer
    return result


I32_MIN, I32_MAX = -(2**31), 2**31 - 1
INTEGER_KEYS = ("times", "count", "amount", "attack", "health", "value", "choose",
                "per_attack", "per_health", "max_count", "threshold", "min", "max",
                "multiplier")
IDENTIFIER_KEYS = ("token", "card", "pool", "era")


def check_structured(effect):
    """按引擎 validate.rs 的同一组规则校验结构化效果，返回违规消息。

    `structured_effects` 在输出前调用，保证 `make data` 通过的数据能被引擎加载；
    规则与 Rust `effects/validate.rs` 一一对应，改一处必须同步另一处。
    """
    trigger = effect["trigger"]
    op = effect["op"]
    selector = effect["selector"]
    params = effect["params"]
    violations = []

    if trigger in ("aura", "conditional_aura") and op not in ("modify_stats", "grant_keyword"):
        violations.append(f"光环触发只能用 modify_stats / grant_keyword，实为 {op}")

    for key in INTEGER_KEYS:
        value = params.get(key)
        if isinstance(value, int) and not I32_MIN <= value <= I32_MAX:
            violations.append(f"参数 {key} 超出 i32 范围：{value}")

    if "times_if" in params:
        times = params["times_if"]["times"]
        if op != "growth" or "times" not in params:
            violations.append("timesIf 只能与 Growth 的 times 同时出现")
        if not 0 <= times <= I32_MAX:
            violations.append(f"timesIf 的次数非法：{times}")

    if "condition" in params and not 0 <= params["condition"]["count"] <= I32_MAX:
        violations.append(f"condition 的 count 非法：{params['condition']['count']}")

    if "multiplier" in params:
        if "times_from" not in params:
            violations.append("multiplier 只能与 timesFrom 同时出现")
        elif params["multiplier"] < 0:
            violations.append(f"multiplier 不能为负：{params['multiplier']}")
    if params.get("times_from") == "gold" and trigger not in ("on_turn_start", "on_play"):
        violations.append("timesFrom=gold 只能用于回合开始时或战吼")

    for key in IDENTIFIER_KEYS:
        if key in params and not params[key]:
            violations.append(f"参数 {key} 不能为空")

    if "keyword" in params:
        keyword = params["keyword"]
        base = keyword["keyword"]
        layer = keyword.get("value", params.get("value"))
        # 传染作为战斗期限的关键词可以不写层数；永久授予仍必须带层数。
        bare_combat_contagion = (
            base == "contagion" and layer is None and params.get("duration") == "combat")
        if op == "remove_keyword":
            # 引擎按压制的关键词整体生效，层数语义未定义，带层数直接拒绝。
            if layer is not None:
                violations.append(f"keyword {base} 禁止层数与 value")
        elif bare_combat_contagion:
            pass
        elif base in audit_effects.VALUE_KEYWORDS:
            if layer is None:
                violations.append(f"keyword {base} 必须带层数")
            elif not 0 <= layer <= I32_MAX:
                violations.append(f"keyword {base} 的层数不能为负：{layer}")
        elif layer is not None:
            violations.append(f"keyword {base} 禁止层数与 value")

    if op == "discover" and params.get("choose") != 1:
        violations.append(f"Discover 的 choose 必须为 1，实为 {params.get('choose')!r}")

    if op == "gain_minion" and params.get("from") not in (None, "shop"):
        violations.append(f"GainMinion 的 from 只接受 shop，实为 {params.get('from')!r}")

    if op == "grant_minion":
        if params.get("to") != "hand":
            violations.append(f"GrantMinion 的 to 只接受 hand，实为 {params.get('to')!r}")
        level = params.get("level")
        if level != "next" and not (isinstance(level, str) and level.isdigit()):
            violations.append(f"GrantMinion 的 level 只接受 next 或星级，实为 {level!r}")

    if selector["kind"] == "side" and selector["side"] not in ("friendly", "enemy", "both"):
        violations.append(f"选择器阵营非法 {selector['side']!r}")
    if selector["kind"] == "target" and "zone" in selector:
        if selector["zone"] not in ("hand", "shop", "board"):
            violations.append(f"目标区域非法 {selector['zone']!r}")

    return violations


def _json_times_if(value):
    """把 `<键>:<值>:<次数>` 转为结构化。

    格式与取值域由 validate_docs.times_if_errors 先行校验，这里只做拆分。
    """
    parts = value.split(":")
    if len(parts) == 3 and parts[0] in TIMES_IF_KEYS:
        key, filter_value, times = parts
    else:
        raise ValueError(f"timesIf 无法解析: {value!r}")
    return {"key": key, "value": filter_value, "times": int(times)}


def _json_params(params):
    """把 DSL 参数字典转成带类型的结构。"""
    result = {}
    for key, value in params.items():
        if key == "type":
            result["card_type"] = value
        elif key in (
            "times",
            "count",
            "amount",
            "attack",
            "health",
            "value",
            "choose",
            "perAttack",
            "perHealth",
            "maxCount",
            "threshold",
            "turns_max",
            "hp",
            "repay",
            "turns",
            "min",
            "max",
            "multiplier",
            "layers",
            "layerDelta",
            "damage",
        ):
            name = {
                "perAttack": "per_attack",
                "perHealth": "per_health",
                "maxCount": "max_count",
                "layerDelta": "layer_delta",
            }.get(key, key)
            result[name] = int(value)
        elif key in ("canKill", "healthOnly", "statsOnly", "free"):
            name = {
                "canKill": "can_kill",
                "healthOnly": "health_only",
                "statsOnly": "stats_only",
                "free": "free",
            }[key]
            result[name] = value == "true"
        elif key == "timesIf":
            result["times_if"] = _json_times_if(value)
        elif key == "timesFrom":
            result["times_from"] = value
        elif key == "condition":
            result["condition"] = _json_condition(value)
        elif key == "when":
            filter_key, filter_value = value.split("=", 1)
            result["when"] = {"key": filter_key, "value": filter_value}
        elif key == "keyword":
            result["keyword"] = _json_keyword(value, params)
        elif key == "onDeath":
            result["on_death"] = value
        else:
            result[key] = value
    return result


def structured_effects(value):
    """把技能 effects DSL 编译为结构化数组；非法输入抛 ValueError。"""
    effects, errors = validate_docs.parse_effects(value)
    if errors:
        raise ValueError("; ".join(errors))

    result = []
    for effect in effects:
        trigger = effect["trigger"]
        op = effect["op"]
        params = effect["params"]
        violations = list(audit_effects.check_effect(
            trigger, op, params, effect["selector"]))
        structured = {
            "trigger": TRIGGER_JSON[trigger],
            "op": OP_JSON[op],
            "selector": _json_selector(effect["selector"]),
            "params": _json_params(params),
        }
        violations.extend(check_structured(structured))
        if violations:
            raise ValueError(f"{trigger}|{op}: " + "; ".join(violations))
        result.append(structured)
    return result


def parse_categories(value):
    """把 `kind:value` 列表转成 `[{"kind": ..., "value": ...}]`；省略时为 []。

    前缀与取值由 validate_docs 校验；这里只做拆分，未知前缀直接报错。
    """
    if value is None:
        return []
    if not isinstance(value, list):
        raise ValueError(f"categories 必须是列表，实为 {value!r}")
    items = []
    for item in value:
        kind, _, target = str(item).partition(":")
        if kind not in CATEGORY_KINDS or not target:
            raise ValueError(f"categories 项无法解析: {item!r}")
        items.append({"kind": kind, "value": target})
    return items


def card_entry(doc, scientists=None):
    return {
        "id": doc["id"],
        "scientist": doc["id"] in (scientists or ()),
        "card_type": doc["card_type"],
        "in_shop_pool": doc.get("in_shop_pool", False),
        "enabled": bool(doc.get("enabled", False)),
        "categories": parse_categories(doc.get("categories")),
        "taxon": doc["taxon"],
        "subtype": doc.get("subtype"),
        "level": doc["level"],
        "era": doc.get("era"),
        "attack": doc.get("attack"),
        "health": doc.get("health"),
        "skills": doc.get("skills", []),
        "cost": doc.get("cost"),
        "aura_core": doc.get("aura_core", False),
    }


def hero_entry(doc, scientists=None):
    """英雄卡只输出身份、技能与科学家标记；不含数值、时代与科学分类。"""
    return {
        "id": doc["id"],
        "scientist": doc["id"] in (scientists or ()),
        "categories": parse_categories(doc.get("categories")),
        "enabled": bool(doc.get("enabled", False)),
        "skills": doc.get("skills", []),
    }


ABSORB_FIELDS = ("absorb_duration", "absorb_full", "absorb_adjacent", "absorb_kill")


def absorb_entry(doc):
    """把吸收技能的四个 front matter 字段整理为 `absorb` 对象。"""
    present = [field for field in ABSORB_FIELDS if field in doc]
    if not present:
        return None
    keyword = str(doc.get("keyword") or "").split()[0] if doc.get("keyword") else ""
    if keyword != "absorb":
        raise ValueError(f"{doc['id']}: 吸收参数只允许 keyword=absorb")
    missing = [field for field in ABSORB_FIELDS if field not in doc]
    if missing:
        raise ValueError(f"{doc['id']}: 吸收参数缺少 {missing}")
    duration = doc["absorb_duration"]
    if duration not in ("permanent", "combat"):
        raise ValueError(f"{doc['id']}: 吸收时长非法 {duration!r}")
    for field in ("absorb_full", "absorb_adjacent", "absorb_kill"):
        if type(doc[field]) is not bool:
            raise ValueError(f"{doc['id']}: {field} 必须是布尔值")
    return {
        "duration": duration,
        "full": doc["absorb_full"],
        "adjacent": doc["absorb_adjacent"],
        "kill": doc["absorb_kill"],
    }


def skill_entry(doc, renderer=None):
    if doc.get("kind") == "holder":
        return {
            "id": doc["id"],
            "keyword": None,
            "effects": [],
            "cost": None,
            "uses_per_turn": None,
            "kind": "holder",
        }
    if "template" not in doc:
        raise ValueError(f"{doc['id']}: 缺少 template 字段")
    if renderer is None:
        raise ValueError(f"{doc['id']}: 模板实例需要 renderer")
    segments = renderer.instance_segments(doc)
    effects = structured_effects(";".join(segments) if segments else "[]")
    entry = {
        "id": doc["id"],
        "keyword": doc.get("keyword"),
        "effects": effects,
        "cost": doc.get("cost"),
        "uses_per_turn": doc.get("uses_per_turn"),
    }
    absorb = absorb_entry(doc)
    if absorb is not None:
        entry["absorb"] = absorb
    return entry


TAXONOMY_FILE = "spec/taxonomy.md"
# 分类树中文层级 → 生成物 rank；与 validate_docs.TAXONOMY_RANKS 保持一致。
TAXONOMY_RANKS = {
    "界": "kingdom",
    "门": "phylum",
    "纲": "class",
    "目": "order",
    "科": "family",
    "技术分类": "technique",
    "学科": "discipline",
}


def _section_rows(text, heading):
    """返回指定小节的表格数据行（单元格列表）。

    heading 不含 `## ` 前缀；`#` 数量不限，匹配同标记数的下一个标题即为小节结尾。
    """
    match = re.search(rf"(?m)^(##+) {re.escape(heading)}\s*$", text)
    if not match:
        raise ValueError(f"缺少「## {heading}」小节")
    marks = match.group(1)
    rest = text[match.end():]
    next_heading = re.search(rf"(?m)^{marks} ", rest)
    if next_heading:
        rest = rest[:next_heading.start()]
    rows = []
    for line in rest.splitlines():
        line = line.strip()
        if not line.startswith("|"):
            continue
        cells = [cell.strip() for cell in line.strip("|").split("|")]
        if cells[0] == "id" or set(cells[0]) <= {"-"}:
            continue
        rows.append(cells)
    return rows


def parse_taxonomy(path):
    """解析 taxonomy.md，返回 {"nodes": [...], "playstyles": [...]}。

    rank 由中文层级映射为英文；节点按 id 排序以保证确定性。
    """
    text = pathlib.Path(path).read_text(encoding="utf-8")
    nodes = []
    for cells in _section_rows(text, "1. 科学分类树"):
        if len(cells) != 5:
            raise ValueError(f"{path.name}: 分类树行列数非法 {cells!r}")
        node_id, _, parent, rank, _ = cells
        nodes.append({
            "id": node_id,
            "parent": parent or None,
            "rank": TAXONOMY_RANKS[rank],
        })
    playstyles = [cells[0] for cells in _section_rows(text, "2. 玩法")]
    return {
        "nodes": sorted(nodes, key=lambda node: node["id"]),
        "playstyles": playstyles,
    }


def build(root):
    """返回文件名到确定性 JSON 文本的映射。"""
    content = pathlib.Path(root) / "docs" / "current" / "product" / "content"
    renderer = skill_templates.Renderer(content)
    scientists = {
        entry["id"]
        for entry in validate_docs.parse_named_cards()
        if entry["tier"] == "A"
    }
    cards = [card_entry(doc, scientists) for doc in load_docs(content, "cards")]
    heroes = [hero_entry(doc, scientists) for doc in load_docs(content, "heroes")]
    skills = [skill_entry(doc, renderer) for doc in load_docs(content, "skills")]
    taxonomy = parse_taxonomy(content / TAXONOMY_FILE)
    return {
        "cards.json": dumps(cards),
        "heroes.json": dumps(heroes),
        "skills.json": dumps(skills),
        "config.json": dumps(CONFIG),
        "taxonomy.json": dumps(taxonomy),
    }


def write(root, output_dir):
    """将生成结果写入 output_dir（不存在时创建）。"""
    out = pathlib.Path(output_dir)
    out.mkdir(parents=True, exist_ok=True)
    data = build(root)
    for name in FILES:
        (out / name).write_text(data[name], encoding="utf-8")


def check(output_dir):
    """比较当前生成结果与已提交数据；返回差异文件名列表。"""
    out = pathlib.Path(output_dir)
    data = build(ROOT)
    drift = []
    for name in FILES:
        path = out / name
        if not path.exists() or path.read_text(encoding="utf-8") != data[name]:
            drift.append(name)
    return drift


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="检测生成数据是否漂移，有差异退出 1")
    parser.add_argument("--output", default=str(DEFAULT_OUTPUT), help="输出目录")
    args = parser.parse_args(argv)
    if args.check:
        drift = check(args.output)
        if drift:
            print(f"数据漂移 {len(drift)} 个文件：{', '.join(drift)}")
            return 1
        print("生成数据无漂移")
        return 0
    write(ROOT, args.output)
    print(f"已生成 {len(FILES)} 个文件到 {args.output}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
