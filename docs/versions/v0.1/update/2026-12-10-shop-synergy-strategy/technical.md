# 商店刷新协同关系策略

状态：已确认

关联需求：[R-SYS-RULE-069](../../../../requirements/system-shop-synergy-strategy.md)

## 改动边界

- 规则引擎：`server/crates/rule-engine`
  - 新增关系表类型与加载：`src/relations.rs`
  - `Catalog` 增加只读关系表；`from_json` 保持签名不变，默认空表
  - `GameConfig` 增加 `shop_strategy`，缺省 `most_relevant`
  - 商店抽取在 `recruit.rs` 内接入策略；冻结、池份、费用逻辑不变
- 训练侧：`server/crates/ai-train`
  - 新增 `relations` 子命令，用当前卡表跑启发式自博弈并统计关系
  - 产物写入 `server/data/current/relations.json`
- 数据校验：`scripts/validate_relations.py`，接入 `make data-check`
- 加载点：`sim::embedded_catalog`、`room-service::load_catalog` 读取关系表
- 不改客户端、不改协议、不改数据库

## 关系表

### 数据来源

关系来自训练侧自博弈统计，不依赖神经权重，因此当前卡表可以直接生成：

- 默认启发式策略、8 人局、种子 `0`、`--games 5000`。
- 每局结束后读取每名玩家的最终棋盘（去重的卡牌 id 集合）与英雄。
- 每名玩家按最终名次加权：`weight = 9 - rank`（第 1 名 8，第 8 名 1）。
- 卡牌-卡牌：同一玩家棋盘内任意不同两张卡记一次共现，按 `weight` 累加；同时累加单卡权重与总权重。
- 卡牌-英雄：棋盘内每张卡与玩家英雄记一次共现，按 `weight` 累加；同时累加单卡权重、英雄权重与总权重。

### 打分

- 共现强度用平滑提升度：`lift = (w_ab + 1) * W / ((w_a + 1) * (w_b + 1))`，其中 `W` 为总权重。
- 只保留 `lift > 1` 且单卡/英雄权重达到最小样本门槛（默认 20）的关系。
- 每一行（卡牌行或英雄行）内部按 `lift` 降序、`id` 升序稳定排序。
- 行内分档：第 `rank` 名（0 起）的相关性 = `max(1, 10 - rank * 10 / n)`，`n` 为该行正相关关系数。这样每行的前 10% 为 `10`，最低档为 `1`；没有正相关关系时为 `0`。
- 卡牌-卡牌查询取双向最大值：`rel(a,b) = max(row[a][b], row[b][a])`。卡牌-英雄按卡牌行查询。

### 文件格式

`server/data/current/relations.json`：

```json
{
  "schema_version": 1,
  "catalog_hash": "<当前卡表 FNV-1a 指纹>",
  "generated": {
    "games": 5000,
    "seed": 0,
    "policy": "heuristic",
    "weight": "9-rank"
  },
  "card_card": { "<卡牌 id>": { "<卡牌 id>": 10 } },
  "card_hero": { "<卡牌 id>": { "<英雄 id>": 10 } }
}
```

- 只写非零条目，键排序，UTF-8、两空格缩进、末尾换行。
- `catalog_hash` 沿用 `ai_core::catalog_hash`，与训练产物同口径。
- 加载时校验所有 id 存在于当前目录、值在 `0..=10`；未知 id 或越界值拒绝加载。

## 规则引擎接入

### 类型

```rust
pub enum ShopStrategy { Random, MostRelevant }

pub struct Relations { /* card_card, card_hero */ }

impl Relations {
    pub fn relevance(&self, card: &str, hero: Option<&str>, board: &[String], hand: &[String]) -> u8;
}
```

- `relevance` 对棋盘与手牌取最大，再与英雄相关性取最大；候选自身不参与。
- 关系表为空时恒为 `0`。

### 商店抽取

`recruit::roll_player` 在抽每个槽位前构造上下文（英雄、棋盘、手牌的卡牌 id 快照），把 `relations`、`strategy` 与上下文传给 `draw_shop_card`：

1. 按 `shop_weights` 选星级（不变）。
2. 收集该星级的合格候选（`in_shop_pool`、玩法命中、池份 > 0；不变）。
3. 策略为 `MostRelevant` 且关系表非空时，筛出 `relevance == 10` 的随从子集。
4. 子集为空时，按原口径在全部候选里均匀取一张（RNG 消耗与旧版一致）。
5. 子集非空时，先按原候选中的「随从 / 效果牌」数量比例抽类别：抽中效果牌则在全部效果牌里均匀取，抽中随从则在相关性 10 的子集里均匀取。效果牌不参与关系打分，商店中的效果牌比例保持不变。
6. 扣池（不变）。

冻结槽位在进入抽取前已跳过；`preserve_frozen`、旧槽位归还、实例编号分配均不修改。

### 配置

`config.json` 新增：

```json
"shop_strategy": "most_relevant"
```

取值 `random` / `most_relevant`。缺省 `most_relevant`；关系表为空时行为等价于 `random`。

## 训练侧命令

```bash
cd server && cargo run --release -p ai-train -- relations \
  --games 5000 --seed 0 --out data/current/relations.json
```

- 命令使用 `Catalog::from_json`（此时关系表为空，商店回退随机）构造一局又一局。
- 复用 `Engine::from_catalog` 与 `sim::play_game_with`，不新开随机源。
- 输出前校验 `catalog_hash`、id 与分档范围；任何不一致直接失败，不写半成品。

`make ai-relations` 包装上述命令，默认参数可用 `RELATION_GAMES` / `SEED` 覆盖。

## 验证

| 项 | 方式 |
| --- | --- |
| 关系表结构与 id | `python3 scripts/validate_relations.py`、`make data-check` |
| 规则引擎策略 | `cargo test -p rule-engine relations` / `recruit` 新增用例 |
| 效果牌比例不被关系筛选挤掉 | 按原候选数量比例决定类别；集成用例允许效果牌槽位 |
| 关系生成 | `cargo test -p ai-train relations`（小样本夹具） |
| 确定性 | `make sim-determinism` |
| 服务端整体 | `make test-no-ai`、`make lint` |
| 客户端无改动 | 不跑客户端矩阵 |

## 文档

- 产品规则：[核心规则](../product/rules/core-rules.md) §4.1 增加策略说明
- 技术现状：[AI 机器人与训练](../technical/ai-bot-training.md) 增加关系表一节
- 决策记录：`docs/decisions/0009-shop-synergy-relation-table.md`
