# 内容实体

本文索引 `content/entities/` 下的四类实体目录；每个文件是一个实体，文件名等于 `id`，字段规范见[内容规范](../spec/README.md)。

| 目录 | 数量 | 内容 |
| --- | --- | --- |
| [卡牌](cards/README.md) | 629 | 随从与效果牌实体，进池与非池共用目录，由 `in_shop_pool` 区分 |
| [英雄卡](heroes/README.md) | 32 | 开局选英雄用的独立卡牌实体，与同 id 随从卡分池 |
| [技能](skills/README.md) | 533 | 技能实体，按 `template` 引用模板并只写参数 |
| [技能模板](templates/README.md) | 229 | 作者层原子技能，构建期展开为 `effects` |

- 卡牌与技能实体是唯一数据源，构建期由 `scripts/gen_card_data.py` 生成到 `server/data/current/`。
- 卡牌、技能与模板索引由 `scripts/render_docs.py` 维护派生行；英雄卡索引为手写索引。
- 模板字段与渲染规则见[技能模板规范](../spec/template.md)。
