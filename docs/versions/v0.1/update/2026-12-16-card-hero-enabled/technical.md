# 卡牌与英雄启用开关技术方案

状态：已实现

## 1. 边界

- 内容源：卡牌与英雄实体 front matter 新增 `enabled`，生成数据 `cards.json` / `heroes.json` 保留全链条目并带 `enabled` 字段；`server/data/current/client-content.json` 只输出启用项。
- 规则引擎：新增 `enabled` 字段，所有卡池获取入口按 `enabled` 过滤；英雄候选取消玩法过滤；容器卡入手即摇显性技能。
- 训练：沿用规则引擎的池过滤；run 元数据记录启用集合指纹；不改变卡表指纹与网络形状。
- 客户端：直接消费过滤后的 `client-content.json`，不新增过滤逻辑。
- 配置：1 星随从份数 16 → 15。

## 2. 内容数据与生成

- `scripts/gen_card_data.py`：
  - `card_entry` 与 `hero_entry` 输出 `enabled: doc.get("enabled", false)`。
  - `CONFIG.pool_counts` 改为 `[15, 15, 13, 11, 9, 7, 5]`。
- `scripts/gen_client_data.py`：组装 `client-content.json` 时 `cards`、`heroes` 只保留 `enabled: true` 的条目；`skills`、`taxonomy` 原样下发；`enabled` 字段不下发。
- 客户端图鉴冒烟数量断言改为从 `CardDB` 动态取数，不再写死数量。

## 3. 校验

`scripts/validate_docs.py`：

- 字段类型：`enabled` 必须为布尔值。
- 启用子集：`enabled` 且 `in_shop_pool` 的卡牌与 `enabled` 的英雄参与新门禁：
  - 单玩法启用随从 ≤ 25、启用效果牌 ≤ 12；
  - 任意 5 玩法组合每星级启用随从 ≥ 8；
  - 单局池 125–175 打印报告；
  - 启用英雄 32 张；通用英雄按技能结构化参数不含任何玩法 id 判定，≥ 15；13 玩法各 ≥ 1。
- 原有全链校验保持作用于全部实体。
- `make data-check-pool` 以启用子集门禁为硬门禁；默认运行打印报告与警告。

## 4. 规则引擎

- `Card` / `HeroCard` 增加 `enabled: bool`；`RawCard` / `RawHeroCard` 以 `#[serde(default)]` 缺省 `false`；加载期把 `enabled` 写入结构体。
- 统一过滤口径 `in_shop_pool && enabled`：
  - `build_pool` 只给启用随从填份；因此商店抽取、共享池份数与商店槽位天然只剩启用卡。
  - `recruit::is_eligible`、`is_level_minion`、`first_eligible`、`GrantMinion` 候选；
  - `triple::is_discover_candidate`（三连奖励与发现）；
  - `scientist::grant_scientist_card` 效果牌候选；
  - `achievements::grant_random_effect_card`；
  - `exec` 的发现、复制/按卡名召唤与 `shop_effects` 的商店相关候选。
- 英雄候选：`candidates::allocate_candidates` 只按 `enabled` 过滤，不再按本局玩法过滤；`sim::assign_heroes` 同口径。
- 容器卡：`MinionInstance::duality_choice` 在入手手牌时立即按 `Stream::Effects` 摇定一次（购买、发现、获得、复制、三连金色、战后回手/复制），回合开始再按现有规则重摇；`effects_of_hand` 维持「有显性技能只用显性技能」。

## 5. 训练

- 自对弈、模拟与评测使用规则引擎的池与英雄候选过滤，自动只出现启用内容。
- `ai-core` 新增 `enabled_catalog_hash`（只哈希启用的卡、英雄及引用技能 id），记录到训练 manifest 与 run 元数据；`catalog_hash` 不变，不触发重训。

## 6. 其它修复

- 星数与文档：`economy-and-numbers.md` §4、`data-overview.md`、`spec/card.md`、`spec/skill.md` 等数量对齐实测值并补充启用统计。
- 卡牌索引与英雄索引改为由实体生成（`scripts/gen_content_indexes.py`），校验脚本或 `make data-check` 检测漂移；补充缺失 6 张进池卡与效果文本、补齐全部英雄技能列。
- 伽利略 `telescope-observation` 费用 0 → 2。
- 容器卡当回合买入打出补引擎测试。

## 7. 启用子集挑选

- 从 `in_shop_pool` 卡牌出发，按单玩法上限剪枝，约束任意 5 玩法每星级随从 ≥ 8；优先保留具名卡并控制单局池 125–175。
- 英雄取 26 张通用英雄 + 6 张有特色的玩法绑定英雄，覆盖 13 玩法。
- 结果写回实体 front matter 的 `enabled: true`，并在 `docs/versions/v0.1/enabled-content.md` 保留启用快照。
