# 具名卡题材贴合与独特性强化 技术方案

状态：已确认
关联需求：[R-CONT-DATA-056 具名卡题材贴合与独特性强化](../../../../requirements/named-card-identity.md)

## 1. 边界

- 纯数据层改动：新建技能实例、组合现有 218 个模板；不新增模板、不新增 effect op、不改 `rule-engine`、不改 DSL 白名单。
- 只改 A 档 65 张具名人物卡与 B 档具名概念牌；通用单位、非池卡与英雄技能不动。
- 改随从卡 `play:` / `name` 时同步同名英雄卡的同名字段，英雄 `skills` 不动。

## 2. 数据与清单

- 新增 `docs/current/product/content/spec/named-cards.md`：`| id | 档 |` 表格，登记全部纳入本需求的具名卡。
- 每张具名卡的 `## 设计说明` 必须含一行 `题材对应：<人物/概念> → <机制对应>`；被改动的卡写完整设计说明，未改动的卡可只写该行。
- 单卡新效果必须新建 `entities/skills/<id>.md`；不得修改被多张卡引用的技能。失去全部引用的旧技能保留，供后续卡牌重新赋能。

## 3. 校验

`scripts/validate_docs.py` 新增：

- `parse_named_cards(path=NAMED_FILE) -> list[dict]`：解析清单表格。
- `ordered_skill_signature(doc) -> tuple[str, ...]`：完整 `skills` 列表按顺序。
- `named_card_errors(named, cards) -> list[str]`：
  - 清单内 id 必须存在且 `in_shop_pool: true`；
  - `## 设计说明` 必须含「题材对应：」；
  - 签名不得与任何进池卡相同。
- `main()` 在 `check_cards` 后调用并 `fail`。

测试：`tests/test_named_cards.py`，覆盖解析顺序、缺卡、非进池、与通用卡签名冲突。

## 4. 数值与生成

- 允许调整星级、身材、玩法归属与效果牌费用；必须满足 `STAT_FLOOR`、卡池分布四规则、技能数量上限、关键词时代解锁与专属词约束。
- 具名卡签名唯一优先于技能共享：若复用既有技能会与其他进池卡撞签名，则新建文案相同的独立技能，并写有区分度的 `name`；规范见 `skill.md` §4「具名卡例外」。
- 星级、时代、卡牌类型计数与技能总数是当前快照常量；改动后同步更新 `scripts/validate_docs.py` 的 `EXPECT_ERA`、`EXPECT_LEVEL`、`check_skills` 与 `check_cards` 期望值。
- 生成流程：`make docs-render` → `python3 scripts/validate_docs.py` → `make data` → `make data-check-content`；收尾 `make check`、`make client-check`、`make ai-test`、`make ai-check`。

## 5. 影响面

- `server/data/current/*.json` 与 `client/text/zh_CN.csv` 重新生成；新增文案字符需重跑 `make font-subset`。
- `rule-engine` 只消费数据；`ai-core` 目录指纹已由 `181ba7463bedeace` 变为 `430a820b21cbc482`（具名卡改动后为 `e45de3c07909746f`，随后按「技能不删除」策略恢复两个未引用技能），旧训练权重会被 `NeuralPolicy::load` 拒绝，需要重训；是否重训按需求 Q001 在合入后决定，本任务不执行。
- 文档回写：`design-overview.md` §4 硬约束 2（科学家可按身份带攻击）、`card.md` 具名卡规则、`data-overview.md` 与卡牌索引计数。
