#!/usr/bin/env python3
"""生成客户端各语言文本表 client/text/<locale>.csv。

默认语言 zh-Hans：内容 key（card/skill）由实体文档派生；人工 key（ui/error/枚举）
保留在 CSV 中参与合并。生成部分每次整体重算，人工部分原样保留，未知前缀直接报错。
其他语言：只保留人工 key 与枚举展示 key，key 集合必须与默认语言完全一致；
内容 key（card/skill）不参与界面翻译，出现即报错。
"""

import argparse
import csv
import io
import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))

import gen_card_data
import i18n_terms
import skill_templates
import validate_docs

ROOT = pathlib.Path(__file__).resolve().parent.parent
TEXT_DIR = pathlib.Path("client") / "text"
DEFAULT_LOCALE = "zh-Hans"
CONTENT = pathlib.Path("docs") / "current" / "product" / "content"
# 其他语言允许且必须覆盖的 key：人工 key + 可翻译的枚举展示 key。
INTERFACE_PREFIXES = i18n_terms.MANUAL_PREFIXES + i18n_terms.TRANSLATABLE_ENUM_PREFIXES


def _unescape(value):
    """把 Godot CSV 的 `\\n`、`\\\\` 还原；从左到右扫描，避免二次解码。"""
    result = []
    index = 0
    while index < len(value):
        char = value[index]
        if char == "\\" and index + 1 < len(value):
            nxt = value[index + 1]
            if nxt == "n":
                result.append("\n")
                index += 2
                continue
            if nxt == "\\":
                result.append("\\")
                index += 2
                continue
        result.append(char)
        index += 1
    return "".join(result)


def _escape(value):
    """把真实反斜杠与换行转成 Godot CSV 的单行形式。"""
    return value.replace("\\", "\\\\").replace("\n", "\\n")


def locale_paths(root=ROOT):
    """全部语言文本表，默认语言排第一；默认语言文件必须存在。"""
    text_dir = pathlib.Path(root) / TEXT_DIR
    paths = sorted(text_dir.glob("*.csv"))
    default = text_dir / f"{DEFAULT_LOCALE}.csv"
    if default not in paths:
        raise ValueError(f"{default}: 缺少默认语言文本表")
    return [default] + [path for path in paths if path != default]


def load_existing(path):
    """读取已提交的文本表；文件不存在时返回空字典。"""
    path = pathlib.Path(path)
    locale = path.stem
    if not path.exists():
        return {}
    entries = {}
    with path.open(encoding="utf-8", newline="") as handle:
        rows = csv.reader(handle)
        header = next(rows, None)
        if header != ["keys", locale]:
            raise ValueError(f"{path}: 表头必须为 keys,{locale}，实为 {header!r}")
        for row in rows:
            if not row:
                continue
            if len(row) != 2:
                raise ValueError(f"{path}: 行字段数不是 2：{row!r}")
            if row[0] in entries:
                raise ValueError(f"{path}: 重复的文本 key {row[0]!r}")
            entries[row[0]] = _unescape(row[1])
    return entries


def generated_entries(root):
    """从实体文档派生内容 key 与枚举 key。"""
    content = pathlib.Path(root) / CONTENT
    renderer = skill_templates.Renderer(content)
    entries = {}
    for doc in gen_card_data.load_docs(content, "cards"):
        entries[f"card.{doc['id']}.name"] = doc["name"]
    for doc in gen_card_data.load_docs(content, "skills"):
        if doc.get("name"):
            entries[f"skill.{doc['id']}.name"] = doc["name"]
        if doc.get("kind") == "holder":
            text = str(doc.get("text") or "")
            golden = text
        else:
            text = renderer.instance_text(doc)
            golden = renderer.instance_text(doc, golden=True)
        entries[f"skill.{doc['id']}.text"] = text
        if golden != text:
            entries[f"skill.{doc['id']}.text.golden"] = golden

    raw = validate_docs.load(
        "cards", ["id", "card_type", "taxon", "era"], root=content)
    enum_labels = validate_docs.card_enum_labels(raw, root=content)
    hero_raw = validate_docs.load(
        "heroes", ["id", "name", "categories", "introduction"], root=content)
    for doc in hero_raw:
        entries[f"card.{doc['id']}.name"] = doc["name"]
        entries[f"card.{doc['id']}.introduction"] = doc["introduction"]
    for field, prefix in (("card_type", "enum.card_type."),
                          ("era", "enum.era.")):
        for value, label in enum_labels[field].items():
            entries[prefix + value] = label
    # 玩法与科学分类展示名以 taxonomy.md 为唯一来源；属性表中文名用于冲突校验。
    taxonomy_nodes, playstyles = validate_docs.parse_taxonomy(content / "spec" / "taxonomy.md")
    for playstyle_id, label in playstyles or []:
        entries[f"enum.playstyle.{playstyle_id}"] = label
    # 中立不是玩法表的一行，但 Token 与筛选需要同样的取值入口。
    entries["enum.playstyle.neutral"] = "中立"
    playstyle_ids = {playstyle_id for playstyle_id, _ in playstyles or []}
    for doc in raw + hero_raw:
        for kind, target in validate_docs.parse_categories(doc):
            if kind == "play" and target not in playstyle_ids:
                raise ValueError(
                    f"{doc['id']}: play {target!r} 不在 taxonomy.md 的玩法表中")
    for node_id, node in (taxonomy_nodes or {}).items():
        entries[f"enum.taxon.{node_id}"] = node["name"]
    for value, label in enum_labels["playstyle"].items():
        expected = entries.get(f"enum.playstyle.{value}")
        if expected is not None and expected != label:
            raise ValueError(
                f"卡牌属性表 playstyle {value} 的中文名 {label!r} 与 taxonomy.md "
                f"的 {expected!r} 冲突")
    for value, label in enum_labels["taxon"].items():
        # 属性表「科学分类」列是完整路径，取末级节点名参与比对。
        leaf_label = label.rsplit("›", 1)[-1].strip()
        expected = entries.get(f"enum.taxon.{value}")
        if expected is not None and expected != leaf_label:
            raise ValueError(
                f"卡牌属性表 taxon {value} 的中文名 {leaf_label!r} 与 taxonomy.md "
                f"的 {expected!r} 冲突")
    for slug, label in validate_docs.keyword_labels().items():
        entries[f"enum.keyword.{slug}"] = label
    for value, label in enum_labels["subtype"].items():
        entries[f"enum.subtype.{value}"] = label
    return entries


def merge(existing, generated):
    """丢弃 existing 中生成前缀的 key，保留人工前缀，其余前缀报错。"""
    merged = {}
    for key, value in existing.items():
        if key.startswith(i18n_terms.GENERATED_PREFIXES):
            continue
        if key.startswith(i18n_terms.LEGACY_PREFIXES):
            continue
        if not key.startswith(i18n_terms.MANUAL_PREFIXES):
            raise ValueError(f"未知前缀的文本 key: {key}")
        merged[key] = value
    for key in generated:
        if not key.startswith(i18n_terms.GENERATED_PREFIXES):
            raise ValueError(f"生成 key 前缀非法: {key}")
    merged.update(generated)
    return merged


def validate_translation(path, existing, default_entries):
    """非默认语言：只允许界面 key，且集合与默认语言一致。"""
    required = {key for key in default_entries if key.startswith(INTERFACE_PREFIXES)}
    for key in existing:
        if key.startswith(i18n_terms.CONTENT_PREFIXES):
            raise ValueError(
                f"{path}: 内容文本不参与界面翻译（见 R-CONT-DATA-018）：{key}")
        if not key.startswith(INTERFACE_PREFIXES):
            raise ValueError(f"{path}: 未知前缀的文本 key: {key}")
    missing = sorted(required - set(existing))
    extra = sorted(set(existing) - required)
    if missing:
        raise ValueError(f"{path}: 缺少 {len(missing)} 个界面 key：{', '.join(missing[:10])}")
    if extra:
        raise ValueError(f"{path}: 多出 {len(extra)} 个界面 key：{', '.join(extra[:10])}")
    return dict(existing)


def build(root=ROOT, path=None):
    """返回完整 CSV 文本：表头、按 key 排序、值转义。"""
    if path is None:
        path = pathlib.Path(root) / TEXT_DIR / f"{DEFAULT_LOCALE}.csv"
    path = pathlib.Path(path)
    locale = path.stem
    existing = load_existing(path)
    if locale == DEFAULT_LOCALE:
        entries = merge(existing, generated_entries(root))
    else:
        default_path = path.parent / f"{DEFAULT_LOCALE}.csv"
        entries = validate_translation(path, existing, load_existing(default_path))
    buffer = io.StringIO()
    writer = csv.writer(buffer, lineterminator="\n")
    writer.writerow(["keys", locale])
    for key in sorted(entries):
        writer.writerow([key, _escape(entries[key])])
    return buffer.getvalue()


def write(root=ROOT, path=None):
    """按 build 结果写入一个文本表。"""
    path = pathlib.Path(path) if path is not None else (
        pathlib.Path(root) / TEXT_DIR / f"{DEFAULT_LOCALE}.csv")
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(build(root, path), encoding="utf-8")


def write_all(root=ROOT):
    """按默认语言在前的顺序写入全部文本表。"""
    for path in locale_paths(root):
        write(root, path)


def check(paths=None, root=ROOT):
    """比较文本表与生成结果；一致返回空列表。"""
    if paths is None:
        paths = locale_paths(root)
    drift = []
    for path in paths:
        path = pathlib.Path(path)
        if not path.exists() or path.read_text(encoding="utf-8") != build(root, path):
            try:
                drift.append(str(path.relative_to(root)))
            except ValueError:
                drift.append(str(path))
    return drift


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="检测文本表是否漂移，有差异退出 1")
    parser.add_argument("--output", default="", help="只处理指定语言文件")
    args = parser.parse_args(argv)
    paths = [pathlib.Path(args.output)] if args.output else locale_paths(ROOT)
    if args.check:
        drift = check(paths)
        if drift:
            print(f"文本漂移 {len(drift)} 个文件：{', '.join(drift)}")
            return 1
        print("文本表无漂移")
        return 0
    if args.output:
        write(ROOT, paths[0])
        print(f"已生成文本表 {paths[0]}")
    else:
        write_all(ROOT)
        print("已生成全部文本表")
    return 0


if __name__ == "__main__":
    sys.exit(main())
