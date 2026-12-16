#!/usr/bin/env python3
"""重写 v0.1 内容文档中的派生小节。

技能实例与卡牌的「效果」正文和属性表派生行由模板与引用生成；本脚本按源文档
重写这些片段，手写小节（设计说明、出处等）原样保留。`--check` 只报告漂移，
不写文件，供 `make data-check` 拦截文档与数据不一致。
"""

import argparse
import pathlib
import re
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))

import gen_card_data
import skill_templates
import validate_docs

ROOT = pathlib.Path(__file__).resolve().parent.parent
CONTENT = pathlib.Path("docs") / "current" / "product" / "content"

README = "README.md"
SKILL_INDEX_HEADER = "| 技能 | 关键词 | 文本 | 引用数 |"
TEMPLATE_INDEX_HEADER = "| 模板 | 类型 | 触发 | 原语 |"


def _set_section(text, heading, body):
    """把「## <heading>」小节正文替换为 body（行列表），保留其余小节。"""
    lines = text.split("\n")
    start = None
    for index, line in enumerate(lines):
        if line.strip() == f"## {heading}":
            start = index + 1
            break
    if start is None:
        raise ValueError(f"缺少「## {heading}」小节")
    end = len(lines)
    for index in range(start, len(lines)):
        if lines[index].startswith("## "):
            end = index
            break
    # 保留原标题与正文之间的空行数量，避免只改正文时制造无意义 diff。
    blanks = 0
    while start + blanks < end and not lines[start + blanks].strip():
        blanks += 1
    rest = lines[end:]
    rebuilt = lines[:start] + [""] * max(blanks, 1) + list(body)
    if rest:
        rebuilt += [""] + rest
    return "\n".join(rebuilt).rstrip("\n") + "\n"


def _table(rows):
    """属性表：表头、分隔行与数据行。"""
    return ["| 属性 | 值 |", "| --- | --- |"] + list(rows)


def _keyword_label(keyword, keyword_labels):
    """`breed 1` 渲染为「繁衍 1」；无层数时只取名词。"""
    slug, _, level = str(keyword).partition(" ")
    label = keyword_labels[slug]
    return f"{label} {level}" if level else label


def _skill_table(doc, keyword_labels):
    keyword = doc.get("keyword")
    rows = [
        f"| id | {doc['id']} |",
        f"| 关键词 | {_keyword_label(keyword, keyword_labels) if keyword else '无'} |",
    ]
    if "template" in doc:
        ids = "；".join(call.template_id
                        for call in skill_templates.parse_template_field(doc["template"]))
        rows.append(f"| 模板 | {ids} |")
    if doc.get("cost") is not None:
        rows.append(f"| 费用 | {doc['cost']} |")
    if doc.get("uses_per_turn") is not None:
        rows.append(f"| 每回合次数 | {doc['uses_per_turn']} |")
    return rows


def _attrs_rows(attrs):
    """属性表数据行：键值对按 expected_*_attrs 的顺序输出。"""
    return [f"| {key} | {value} |" for key, value in attrs.items()]


def _card_body(card, skills, renderer):
    """卡牌「效果」正文：按 skills 顺序拼接技能文本。"""
    texts = [renderer.instance_text(skills[skill_id])
             for skill_id in card.get("skills", [])]
    return ["；".join(texts) if texts else "无"]


def _prepare_context(content, keyword_labels):
    """填充 validate_docs 的展示上下文，供 expected_*_attrs 使用。"""
    nodes, playstyles = validate_docs.parse_taxonomy(content / "spec" / "taxonomy.md")
    validate_docs.TAXONOMY_NODES = nodes or {}
    validate_docs.TAXONOMY_CHILDREN = {}
    validate_docs.TAXONOMY_ORDER = {
        node_id: index for index, node_id in enumerate(nodes or {})
    }
    validate_docs.PLAYSTYLE_NAMES = dict(playstyles or {})
    validate_docs.KEYWORD_LABELS = keyword_labels
    cards = gen_card_data.load_docs(content, "cards")
    for doc in cards:
        doc["_file"] = f"{doc['id']}.md"
    validate_docs.ENUM_LABELS = validate_docs.card_enum_labels(cards, root=content)


def _skill_index_rows(skills, renderer, refs):
    """技能索引表行，按 id 升序；引用数只统计卡牌（不含英雄卡）。"""
    rows = []
    for skill_id in sorted(skills):
        doc = skills[skill_id]
        keyword = doc.get("keyword") or "无"
        text = renderer.instance_text(doc).replace("|", "\\|")
        rows.append(f"| [{skill_id}]({skill_id}.md) | {keyword} | {text} "
                    f"| {refs.get(skill_id, 0)} |")
    return rows


def _render_readme(text, skills, renderer, refs):
    """重建技能索引表行与文档数；表格之外的手写内容原样保留。"""
    lines = text.split("\n")
    rebuilt = []
    index = 0
    replaced = False
    while index < len(lines):
        if lines[index].strip() == SKILL_INDEX_HEADER:
            if index + 1 >= len(lines):
                raise ValueError("技能索引缺少表头分隔行")
            rebuilt.extend([lines[index], lines[index + 1]])
            index += 2
            while index < len(lines) and lines[index].startswith("|"):
                index += 1
            rebuilt.extend(_skill_index_rows(skills, renderer, refs))
            replaced = True
            continue
        rebuilt.append(lines[index])
        index += 1
    if not replaced:
        raise ValueError("技能索引缺少表头")
    text = "\n".join(rebuilt)
    text, count = re.subn(r"(v0\.1 的 )\d+( 个技能实体文档)",
                          rf"\g<1>{len(skills)}\g<2>", text)
    if count != 1:
        raise ValueError("技能索引缺少「v0.1 的 N 个技能实体文档」说明")
    return text


def _template_index_rows(templates):
    """模板索引表行，按 id 升序；keyword 模板没有触发与原语。"""
    rows = []
    for template_id in sorted(templates):
        doc = templates[template_id]
        rows.append(f"| [{template_id}]({template_id}.md) | "
                    f"{doc.get('kind') or 'effect'} | {doc.get('trigger', '—')} "
                    f"| {doc.get('op', '—')} |")
    return rows


def _render_template_readme(text, templates):
    """重建模板索引表行与文档数；表格之外的手写内容原样保留。"""
    lines = text.split("\n")
    rebuilt = []
    index = 0
    replaced = False
    while index < len(lines):
        if lines[index].strip() == TEMPLATE_INDEX_HEADER:
            if index + 1 >= len(lines):
                raise ValueError("模板索引缺少表头分隔行")
            rebuilt.extend([lines[index], lines[index + 1]])
            index += 2
            while index < len(lines) and lines[index].startswith("|"):
                index += 1
            rebuilt.extend(_template_index_rows(templates))
            replaced = True
            continue
        rebuilt.append(lines[index])
        index += 1
    if not replaced:
        raise ValueError("模板索引缺少表头")
    text = "\n".join(rebuilt)
    text, count = re.subn(r"(下的 )\d+( 个模板实体)",
                          rf"\g<1>{len(templates)}\g<2>", text)
    if count != 1:
        raise ValueError("模板索引缺少「下的 N 个模板实体」说明")
    return text



CARD_INDEX_HEADER = "| 卡牌 | 类型 | 玩法 | 星级 | 数值 | 效果 |"
HERO_INDEX_HEADER = "| 英雄 | 玩法 | 技能 |"


def _index_effect(doc, skills, renderer):
    texts = [renderer.instance_text(skills[skill_id])
             for skill_id in doc.get("skills", []) if skill_id in skills]
    return ("；".join(texts) if texts else "无").replace("|", "\\|")


def _card_index_rows(cards, skills, renderer):
    """卡牌索引表行，按 id 升序。"""
    rows = []
    for doc in sorted(cards, key=lambda item: item["id"]):
        type_label = validate_docs.enum_label("card_type", doc["card_type"])
        plays = validate_docs.play_categories_display(doc)
        era = validate_docs.enum_label("era", doc.get("era", ""))
        if doc["card_type"] == "minion":
            stats = f"攻击 {doc['attack']} / 生命 {doc['health']}"
        else:
            stats = f"费用 {doc['cost']}"
        effect = _index_effect(doc, skills, renderer)
        rows.append(
            f"| [{doc['name']}]({doc['id']}.md) | {type_label} | {plays} "
            f"| {doc['level']} 星 | {era} · {stats} | {effect} |")
    return rows


def _hero_index_rows(heroes):
    """英雄索引表行，按 id 升序；技能列列出全部技能 id。"""
    rows = []
    for doc in sorted(heroes, key=lambda item: item["id"]):
        plays = validate_docs.play_categories_display(doc)
        skills = "；".join(doc.get("skills", [])) or "无"
        rows.append(f"| [{doc['name']}]({doc['id']}.md) | {plays} | {skills} |")
    return rows


def _render_content_index(text, kind, docs, rows):
    """重建卡牌或英雄索引表与数量说明；其余手写内容原样保留。"""
    header = CARD_INDEX_HEADER if kind == "cards" else HERO_INDEX_HEADER
    total = len(docs)
    if kind == "cards":
        pool = [doc for doc in docs if doc.get("in_shop_pool", False)]
        non_pool = [doc for doc in docs if not doc.get("in_shop_pool", False)]
        pool_ids = {doc["id"] for doc in pool}
        non_pool_ids = {doc["id"] for doc in non_pool}
        pool_rows = [row for row, doc in zip(rows, sorted(docs, key=lambda d: d["id"]))
                     if doc["id"] in pool_ids]
        non_pool_rows = [row for row, doc in zip(rows, sorted(docs, key=lambda d: d["id"]))
                         if doc["id"] in non_pool_ids]
    lines = text.split("\n")
    rebuilt = []
    index = 0
    section = ""
    table_count = 0
    while index < len(lines):
        line = lines[index]
        if line.startswith("## "):
            section = line[3:].strip()
        if line.strip() == header:
            if index + 1 >= len(lines):
                raise ValueError("内容索引缺少表头分隔行")
            rebuilt.extend([lines[index], lines[index + 1]])
            index += 2
            while index < len(lines) and lines[index].startswith("|"):
                index += 1
            if kind == "cards":
                rebuilt.extend(non_pool_rows if section == "非池卡" else pool_rows)
            else:
                rebuilt.extend(rows)
            table_count += 1
            continue
        rebuilt.append(line)
        index += 1
    if table_count == 0:
        raise ValueError(f"内容索引缺少表头：{kind}")
    text = "\n".join(rebuilt)
    if kind == "cards":
        text, count = re.subn(
            r"本文索引 \d+ 张卡牌实体文档（\d+ 张进池卡 \+ \d+ 张非池卡）",
            f"本文索引 {total} 张卡牌实体文档（{len(pool)} 张进池卡 + {len(non_pool)} 张非池卡）",
            text)
        if count != 1:
            raise ValueError("卡牌索引缺少数量说明")
        text, count = re.subn(
            r"以下 \d+ 张卡 `in_shop_pool: false`",
            f"以下 {len(non_pool)} 张卡 `in_shop_pool: false`", text)
        if count != 1:
            raise ValueError("卡牌索引缺少非池卡数量说明")
    else:
        text, count = re.subn(r"本文索引 \d+ 张英雄卡", f"本文索引 {total} 张英雄卡", text)
        if count != 1:
            raise ValueError("英雄索引缺少数量说明")
        text, count = re.subn(r"本索引的 \d+ 张英雄", f"本索引的 {total} 张英雄", text)
        if count != 1:
            raise ValueError("英雄索引缺少英雄数量说明")
    return text

def _render(content, keyword_labels):
    """返回 {相对路径: 渲染后文本}。"""
    content = pathlib.Path(content)
    renderer = skill_templates.Renderer(content)
    saved = (validate_docs.TAXONOMY_NODES, validate_docs.TAXONOMY_CHILDREN,
             validate_docs.TAXONOMY_ORDER, validate_docs.PLAYSTYLE_NAMES,
             validate_docs.KEYWORD_LABELS, validate_docs.ENUM_LABELS)
    try:
        _prepare_context(content, keyword_labels)
        return _render_context(content, renderer, keyword_labels)
    finally:
        (validate_docs.TAXONOMY_NODES, validate_docs.TAXONOMY_CHILDREN,
         validate_docs.TAXONOMY_ORDER, validate_docs.PLAYSTYLE_NAMES,
         validate_docs.KEYWORD_LABELS, validate_docs.ENUM_LABELS) = saved


def _render_context(content, renderer, keyword_labels):
    """在已填充的展示上下文中生成所有文档文本。"""
    skills = {doc["id"]: doc for doc in gen_card_data.load_docs(content, "skills")}
    refs = {}
    for card in gen_card_data.load_docs(content, "cards"):
        card_skills = card.get("skills")
        if not isinstance(card_skills, list):
            continue
        for skill_id in card_skills:
            refs[skill_id] = refs.get(skill_id, 0) + 1
    rendered = {}
    for path in sorted((content / "entities" / "skills").glob("*.md")):
        if path.name == README:
            continue
        doc = validate_docs.parse_front_matter(path)
        text = path.read_text(encoding="utf-8")
        text = _set_section(text, "属性", _table(_skill_table(doc, keyword_labels)))
        text = _set_section(text, "效果", [renderer.instance_text(doc)])
        rendered[path.relative_to(content).as_posix()] = text
    for path in sorted((content / "entities" / "cards").glob("*.md")):
        if path.name == README:
            continue
        doc = validate_docs.parse_front_matter(path)
        text = path.read_text(encoding="utf-8")
        attrs = validate_docs.expected_card_attrs(doc, skills)
        text = _set_section(text, "属性", _table(_attrs_rows(attrs)))
        text = _set_section(text, "效果", _card_body(doc, skills, renderer))
        rendered[path.relative_to(content).as_posix()] = text
    for path in sorted((content / "entities" / "heroes").glob("*.md")):
        if path.name == README:
            continue
        doc = validate_docs.parse_front_matter(path)
        text = path.read_text(encoding="utf-8")
        attrs = validate_docs.expected_hero_attrs(doc, skills)
        text = _set_section(text, "属性", _table(_attrs_rows(attrs)))
        text = _set_section(text, "效果", _card_body(doc, skills, renderer))
        rendered[path.relative_to(content).as_posix()] = text
    readme_path = content / "entities" / "skills" / README
    if readme_path.exists():
        rendered["entities/skills/README.md"] = _render_readme(
            readme_path.read_text(encoding="utf-8"), skills, renderer, refs)
    card_docs = gen_card_data.load_docs(content, "cards")
    hero_docs = gen_card_data.load_docs(content, "heroes")
    for kind, docs in (("cards", card_docs), ("heroes", hero_docs)):
        readme_path = content / "entities" / kind / README
        if not readme_path.exists():
            continue
        rows = (_card_index_rows(docs, skills, renderer) if kind == "cards"
                else _hero_index_rows(docs))
        rendered[f"entities/{kind}/README.md"] = _render_content_index(
            readme_path.read_text(encoding="utf-8"), kind, docs, rows)
    templates = {}
    template_dir = content / "entities" / "templates"
    for path in sorted(template_dir.glob("*.md")):
        if path.name == README:
            continue
        doc = validate_docs.parse_front_matter(path)
        templates[doc["id"]] = doc
    readme_path = template_dir / README
    if readme_path.exists():
        rendered["entities/templates/README.md"] = _render_template_readme(
            readme_path.read_text(encoding="utf-8"), templates)
    return rendered


def render(content=CONTENT, write=False):
    """重写派生小节；返回漂移文件列表（相对内容根）。"""
    content = pathlib.Path(content)
    keyword_labels = validate_docs.keyword_labels()
    drift = []
    for name, text in sorted(_render(content, keyword_labels).items()):
        path = content / name
        original = path.read_text(encoding="utf-8")
        if not original.endswith("\n"):
            text = text.rstrip("\n")
        if original == text:
            continue
        drift.append(name)
        if write:
            path.write_text(text, encoding="utf-8")
    return drift


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--content", default=str(ROOT / CONTENT), help="内容根目录")
    parser.add_argument("--check", action="store_true",
                        help="只检测漂移，不写文件；有差异退出 1")
    args = parser.parse_args(argv)
    drift = render(args.content, write=not args.check)
    if args.check:
        if drift:
            print(f"文档漂移 {len(drift)} 个文件：{', '.join(drift)}")
            return 1
        print("派生文档无漂移")
        return 0
    print(f"已重写 {len(drift)} 个文档")
    return 0


if __name__ == "__main__":
    sys.exit(main())
