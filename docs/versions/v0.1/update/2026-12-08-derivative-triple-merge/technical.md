# 招募阶段召唤物参与三连 技术方案

状态：已确认
关联需求：[R-SYS-RULE-063 招募阶段召唤物参与三连](../../../../requirements/derivative-triple-merge.md)

## 1. 边界

- 改规则引擎：三连候选范围、招募期各获得途径的判定补位。
- 改测试与确定性基线：`rule-engine` 三连用例、`sim` 金标准、`ai-core` 观察编码金标准。
- 改文档：核心规则、卡牌规范、卡牌索引、规则引擎与模拟器技术文档、客户端技术文档。
- 不改协议、客户端 UI 结构、商店/发现/共享牌池的过滤口径与召唤物数值。

## 2. 规则引擎

### 2.1 三连候选范围

`server/crates/rule-engine/src/triple.rs`：

- `find_triple` 的 `is_minion` 从 `card_type == Minion && card.in_shop_pool` 改为只判断 `card_type == Minion`；`in_shop_pool: false` 的召唤物进入候选。
- 模块注释与 `find_triple` 文档注释同步改写：三连只排除效果牌、英雄卡、缺失 id 与金色随从，不再按 `in_shop_pool` 过滤。
- `form_golden` 与 `upgrade_to_golden` 不改：召唤物 `pool_copies` 恒为 0，出售只按金色返还 3 金币、不归还牌池份数；`base_stats` 对召唤物同样按金色 ×2。

### 2.2 判定补位

判定统一放在**意图边界**，不在 `summon_recruit` / `resolve_recruit_deaths` 内部内联：多段战吼在召唤后仍有目标选择与后续效果，中途合成会改变目标实例与效果语义，与现行「整套意图结算完再判定」的口径冲突。

| 位置 | 现状 | 本次 |
| --- | --- | --- |
| `recruit.rs::play_card` 随从分支 | 已调用 `check_triple` | 不改（覆盖随从自身入场与战吼召唤） |
| `recruit.rs::play_card` 效果牌分支 | 未调用 | `fire_card` 结算后追加 `check_triple` |
| `recruit.rs::use_hero_power` | 未调用 | `fire_skill` 结算后追加 |
| `recruit.rs::use_minion_ability` | 未调用 | `fire_skill` 结算后追加 |
| `engine.rs::start_turn` | 未调用 | 每个座位的繁衍 → 传染 → 回合开始效果 → 科学家发牌结算后追加，覆盖传染致死触发的亡语与播种召唤 |
| `effects/exec.rs` 招募期伤害效果 | 命中后调用 `resolve_recruit_deaths`，未判定 | 死亡结算后按座位追加 |
| `effects/shop_effects.rs::apply_gain_minion`、`apply_copy`、发现选择、购买 | 已调用 | 不改 |

- `summon_recruit` 与 `resolve_recruit_deaths` 的文档注释补一句：召唤产生的三连由调用方在意图结算后统一判定。
- 战斗侧 `combat.rs` 不改：`find_triple` 只读 `GameState.players[].board`，战斗棋盘是独立的 `CombatField`，战斗内召唤天然不参与三连；`write_back_persistent` 只更新战前实例，召唤物不写回招募棋盘。

### 2.3 语义确认

- 召唤物卡牌 id 唯一（如 `tentacle-token`、`seedling`），与同名池内卡是不同实体，不会串合成。
- 手牌已满兜底、三连奖励发放、出售返还三条沿用 §6.3–§6.7 的既有实现，召唤物不新增分支。
- 回合开始的科学家发牌与三连判定互不影响：发牌只入手牌，判定在其后统一执行。

## 3. 测试

- `server/crates/rule-engine/tests/triple.rs` 新增：
  - 战吼召唤两个同名召唤物 + 棋盘一张同名召唤物 → 合成金色，进手牌；
  - 效果牌召唤两个同名召唤物 + 棋盘一张 → 合成金色（覆盖效果牌分支）；
  - 主动技能召唤物 → 合成金色（英雄技能与随从主动技能各一条）；
  - 招募阶段死亡触发（播种/亡语）召唤出第三张 → 合成金色；
  - 金色召唤物从手牌打出 → 发放「三连奖励」；
  - 出售金色召唤物 → 返还 3 金币、牌池份数不变；
  - 战斗内召唤物不进入三连判定（战斗日志与写回不变）。
- 现有进池卡用例保持通过，不改断言。
- 确定性基线按实测重定（第四十一次重定）：`sim/tests/golden/seed-1-games-20.json` 的 `games[]` 与顶层 `hashes`、`sim_regression.rs` 的 seed 7 / seed 11 哈希。机器人在召唤物可合成后购买与战斗路径改变，属于行为变化，不是测试失败。
- `ai-core` 观察编码同步：`triple_ready`/`copies` 的候选不再看 `in_shop_pool`，改为「非金色随从即三连组件」，`CardFact` 移除失效的 `pool` 字段；`ai-train/src/board_pairs.rs` 的棋盘对观测镜像同一口径；`encoding.rs` 的召唤物断言改为计入三连。金标准哈希不变（夹具只用池内卡）。

## 4. 客户端

- 不改 UI 结构：手牌与棋盘卡面按卡表渲染任意卡牌，召唤物已在卡表中。
- `client/autoload/card_db.gd` 的 `in_shop_pool` 注释改为「是否进入商店卡池、共享牌池与发现」，三连不再受该字段约束。
- 手牌召唤物费用位显示 0（不可购买、打出不花金币）；缺卡面立绘的召唤物（如 `tentacle-token`）沿用首字水印回退。

## 5. 文档回写

- `docs/current/product/rules/core-rules.md`：§6.1 判定范围措辞、§6.8 非池卡改为「参与三连、不进牌池与发现」。
- `docs/current/product/content/spec/card.md`：`in_shop_pool` 字段说明去掉三连。
- `docs/current/product/content/entities/cards/README.md`：非池卡段落同步。
- `docs/current/technical/rule-engine-and-simulator.md`：三连判定范围与基线重定记录。
- `docs/current/technical/client/client.md`：`in_shop_pool` 说明同步。
