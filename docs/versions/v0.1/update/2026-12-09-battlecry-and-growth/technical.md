已实施

# 战吼目标约束与动态成长 技术方案

状态：已确认
关联需求：[R-SYS-RULE-067 战吼目标约束与动态成长](../../../../requirements/battlecry-and-growth.md)

## 1. 边界

- 改规则引擎：`GrowthParams` 新增动态基数与乘数，招募与战斗两条成长路径读取基数，金色翻倍同步。
- 改内容数据：2 个模板改名、1 个模板删除、6 个模板新增；3 个技能去战吼、3 个技能改动态成长、4 个技能新增；9 张卡牌调整技能表。
- 改校验与生成脚本：`validate_docs.py`、`gen_card_data.py`。
- 不改协议字段与客户端代码。

## 2. 规则引擎

`effects/mod.rs`：

```rust
pub enum GrowthBasis { Growth, SourceGrowth, EventTargetContagion, Gold }

pub struct GrowthParams {
    pub times: i32,
    pub times_from: Option<GrowthBasis>,
    pub multiplier: Option<i32>,
    // ...
}
```

- 最终次数 = `times + 基数 × multiplier`；`timesIf` 命中时仍直接覆盖次数，不再叠加动态部分。
- `doubled_outputs`：`times` 翻倍；存在 `times_from` 时 `multiplier` 也翻倍（缺省 1 视为 1）。
- `parse.rs` 接受 `timesFrom` / `multiplier`；`validate.rs` 拒绝「`multiplier` 无 `timesFrom`」「负乘数」「`gold` 用于回合开始与战吼之外」。
- 招募路径从棋盘读取目标/来源成长、事件目标传染与座位金币；战斗路径从 `BattleField` 读取，`gold` 在战斗内按 0 处理（校验已禁止）。
- `gold` 基数按触发时机取值：回合开始效果先于发币结算，`OnTurnStart` 读 `Engine::turn_start_gold`（基础曲线 + 金币上限加成 + 上回合成就奖励 + 七下西洋到账，扣本期借款），与玩家本回合实际看到的金币一致；战吼等其余时机读玩家当前持有的金币。
- 成长层数取 `stats.attack.growth`；死亡随从在死亡结算期间仍在场，亡语按来源成长可读到临终层数。

## 3. 数据

- 模板：`combatstart-damage-random`（原 `on-play-battlecry-damage-random`）、`combatstart-contagion-random`（沿用既有）、`on-death-growth-single-ps-by-source-growth`、`on-play-battlecry-growth-single-ps-by-growth`、`on-play-battlecry-growth-all-by-growth`、`combatstart-growth-all-by-growth`、`attack-self-growth-by-target-contagion`、`turn-start-self-growth-by-gold`。
- 删除 `on-play-battlecry-contagion-random`，其唯一引用改为 `combatstart-contagion-random`。
- 校验：`allowed_triggers("战吼")` 只允许 `OnPlay`；`keyword_text_errors` 拒绝战吼 `OnPlay` 敌方选择器；1–2 星技能上限改为 2。

## 4. 验证

- `make data-check`、`make test-no-ai`、`make lint` 通过；技能 537、效果段 542。
- 新增 Rust 测试覆盖四种动态基数、乘数与金色翻倍。
- 机器人路径改变，`sim/tests/golden/seed-1-games-20.json` 与 `sim_regression.rs` 的 seed 7 / seed 11 哈希按实测重定（第四十三次确定性基线重定）。
