已实施

# 金币结算顺序与窃取目标 技术方案

状态：已确认
关联需求：[R-SYS-RULE-064 金币结算顺序与窃取目标](../../../../requirements/gold-economy-settlement.md)

## 1. 边界

- 改规则引擎：回合开始金币收益延迟入账、`StealGold` 目标参数、经济危机与时间倒流两个新原语、配对时机、弃权配对调整、已淘汰玩家金币发放。
- 改内容数据：新增 3 个模板，改 3 个窃取模板文本与 6 个技能文本，重新生成 `server/data/current/`。
- 改校验与生成脚本、规则与内容文档。
- 不改协议字段、客户端代码与招募阶段的对手展示。

## 2. 规则引擎

### 2.1 回合开始金币收益延迟

`state.rs`：

```rust
pub struct PlayerState {
    // ...
    /// 本回合开始阶段结算出的金币收益；基础金币发放完成后统一叠加。
    pub pending_gold_gain: u16,
    /// 本回合通过购买、刷新、升时代与主动技能实际扣掉的金币；时间倒流返还后清零。
    pub gold_spent_this_turn: u16,
}
```

- `engine.rs::initial_state` 两个字段置 0。
- `engine.rs::start_game` 每人置 0；`start_turn` 每人置 0。
- `effects/exec.rs`：以 `effect.trigger` 判定入账时点，不新增 `EffectCtx` 字段。
  - `GainGold`：`OnCombatWin | OnCombatLoss` 仍写入 `achievements.next_turn_gold_bonus`；`OnTurnStart` 写入 `pending_gold_gain`；其余立即入账。
  - `StealGold`：目标金币立即扣减；己方所得按同一规则分三档入账。
  - `HpForGold`：生命立即扣减（招募阶段最低 1），金币按同一规则入账。
  - `TakeLoan`：金币按同一规则入账，债务与分期立即写入。
  - `SacrificeForGold`：随从立即移除，金币按同一规则入账。
  - `DrainAllGold`：各方金币立即扣减，总额按同一规则入账。
- `engine.rs::start_turn` 基础金币段：先写曲线值、永久上限、下回合金币、七下西洋、借款分期，再叠加 `pending_gold_gain` 并清零。借款先扣，因此不会吃掉回合开始效果收益。
- 已淘汰玩家：`start_turn` 只把金币重置为当前回合曲线值，`pending_gold_gain` 与花费计数清零；不刷新商店、不触发回合开始效果、不处理下回合金币/七下西洋/借款、不参与成长成就。
- `hash.rs`：哈希两个新字段。

语义：回合开始效果仍先于基础金币执行，窃取与换金作用于对手上一回合的余额；收益先记入待发，基础金币发放后叠加，避免被重置覆盖。

### 2.2 窃取目标

`effects/mod.rs`：

```rust
pub enum StealTarget { Previous, Next }

pub struct StealGoldParams {
    pub amount: u8,
    #[serde(default)]
    pub target: StealTarget,
}
```

- `StealTarget` 默认 `Previous`；`effects/parse.rs` 的参数 DSL 接受 `target=previous|next`。
- 目标解析统一放在 `effects/exec.rs`：
  - `Previous`：`state.previous_opponent[seat]`。
  - `Next`：本回合 `state.pairings` 中该座位所在配对；真实战取另一方，幽灵战取 `ghost`，落单且无幽灵返回 `None`。
  - 目标必须是未淘汰玩家；不满足时返回 `None`，不找替代目标，偷 0。
- 所得仍受目标实际金币限制。
- `settle.rs::resolve_ghost` 在触发 `OnCombatWin` / `OnCombatLoss` 前写入 `previous_opponent[seat] = ghost_seat`（无幽灵写 `None`）；幽灵战之后的下一次窃取按「对手已淘汰」偷 0，不沿用更早的真实对手。
- 战斗胜利触发的窃取：目标金币在战斗结算时扣减，己方所得延迟到下回合发放。

### 2.3 经济危机

`effects/mod.rs` 新增原语与参数：

```rust
pub enum Op { /* ... */ RandomGoldTransfer }
pub struct RandomGoldTransferParams { pub min: i32, pub max: i32 }
```

- `effects/exec.rs`：按座位升序遍历除施放者外的全部座位（含已淘汰玩家）；每座从 `Stream::Effects` 取一次均匀整数 `min..=max`。
  - 正数：从该座位取 `min(结果, 该座位金币)`，施放者获得实际值。
  - 负数：施放者支付 `min(-结果, 施放者当前金币)`，该座位获得实际值。
  - 0 不结算。
- `effects/validate.rs`：`min <= max`、`max >= 0`；`min` 允许负数。
- 金色来源不翻倍（效果牌没有金色实例）；`doubled_outputs` 保持参数原样。
- 随机数只来自 `Stream::Effects`，同种子可复现。

### 2.4 时间倒流

`effects/mod.rs` 新增原语与空参数：

```rust
pub enum Op { /* ... */ RefundSpentGold }
pub struct RefundSpentGoldParams {}
```

- `recruit.rs` 在五个实际扣费点累加 `gold_spent_this_turn`：购买、手动刷新、升时代、英雄主动技能、随从主动技能。
- `effects/exec.rs`：返还 `gold_spent_this_turn`（`u8` 饱和），随后清零；返还后新的花费重新累计。
- 卖出返还、被窃取、换金、借款偿还、回合开始借款扣款不计入花费。
- 购买时间倒流自身走购买扣费，因此返还额包含自身购买费。

### 2.5 配对时机

- `engine.rs::start_game`：设置第 1 回合后调用 `pair_round` 生成配对。
- `engine.rs::start_turn`：更新回合与清理状态后、回合开始效果前调用 `pair_round`。
- `settle.rs::finish_recruit`：已有配对时保留，只在配对为空时补生成一次；不再无条件重新配对。
- `settle.rs::forfeit`：仅在 `Recruit` 阶段且配对非空时调整：
  - 弃权者所在真实配对改为另一方对战弃权者的幽灵阵容（`ghost = Some(弃权座位)`）。
  - 弃权者所在幽灵/落单配对直接移除。
  - 其余配对不变；不重新洗牌、不消耗 `Stream::Matchmaking`。
- `view.rs`：`Recruit` 阶段继续返回 `opponent_seat = None`，对手只在 `Combat` / `Settle` 暴露，客户端展示不变。
- 配对提前后，`Stream::Matchmaking` 的消耗时点前移；同一回合内没有其他配对随机消费，序列不变。

### 2.6 测试

新增 `server/crates/rule-engine/tests/gold_turn_start.rs`、`gold_steal.rs`、`gold_economic_crisis.rs`、`gold_time_rewind.rs`、`gold_pairing.rs`，并补现有测试：

- 国富论第 2 回合：曲线 3 + 5 = 8；割股第 2 回合生命 -2、金币 6。
- 监督市场第 2 回合从上一场对手偷 2 金；对手仍拿满基础金币；第 1 回合偷 0。
- 海盗战斗胜利偷 5 金，下回合基础 + 5；目标本期余额立即减少。
- 窃取目标为上一场对手而非金币最多的其他对手；上一场对手已淘汰时偷 0。
- 经济危机 +5 / -1 两个分支：座位升序、含已淘汰玩家、正负均受实际金币限制、总金币守恒。
- 能量吸取按本回合配对立即窃取；幽灵/无配对偷 0。
- 时间倒流返还本回合全部花费（含自身购买费）；返还后计数清零，再花费只返新花费。
- 第 1 回合招募阶段配对已存在；招募结束不重新配对；弃权后其余配对不变、弃权者对手进入幽灵战。
- 已淘汰玩家每回合开始重置为曲线值。
- 更新 `combat_state_hash_matches_golden_baseline` 金标准为 `2e2ebefc4e7a9318`；`pending_gold_gain`、`gold_spent_this_turn` 与配对时点改变机器人路径，`sim/tests/golden/seed-1-games-20.json` 与 `sim_regression.rs` 的 seed 7 / seed 11 哈希按实测重定（第四十二次确定性基线重定）。
- `cargo test -p rule-engine`、`cargo test -p room-service`、`make lint`、`make data-check`、`make sim-determinism` 全绿；AI 训练相关测试不在本次验证范围。

## 3. 内容数据

### 3.1 模板

| id | trigger | op | selector | params | text |
| --- | --- | --- | --- | --- | --- |
| on-play-effect-random-gold-transfer | OnPlayEffect | RandomGoldTransfer | self | min={min},max={max} | 对每个其他座位掷 {min}..{max} 金：正数窃取，负数支付 |
| on-play-effect-refund-spent-gold | OnPlayEffect | RefundSpentGold | self | — | 返还本回合已花费的全部金币 |
| on-play-effect-steal-next-gold | OnPlayEffect | StealGold | self | amount={amount},target=next | 从即将面对的对手处窃取 {amount} 金 |

- `on-play-effect-steal-gold` 文本改为「从上一场对手处窃取 {amount} 金」（`target` 缺省为 `previous`）。
- `on-turn-start-steal-gold` 文本改为「回合开始时，从上一场对手处窃取 {amount} 金」。
- `on-combat-win-steal-gold` 文本改为「战斗胜利后，从刚战斗的对手处窃取 {amount} 金」。
- 「即将面对的对手」需要不同文案，按「措辞变化才新建模板」的约定单列 `on-play-effect-steal-next-gold`，模板参数类型不新增字符串枚举。

### 3.2 技能

| id | 名称 | 模板 |
| --- | --- | --- |
| economic-crisis | 挤兑 | on-play-effect-random-gold-transfer(min=-1,max=5) |
| energy-drain | 虹吸 | on-play-effect-steal-next-gold(amount=3) |
| time-rewind | 时间贴现 | on-play-effect-refund-spent-gold |
| economic-blockade | 禁运 | on-play-effect-steal-gold(amount=3) |
| market-oversight | 市易法 | on-turn-start-steal-gold(amount=2) |
| pirate-steal | 私掠许可证 | on-combat-win-steal-gold(amount=5) |

- 三个技能的效果文本与科普描述同步改写，不再写「从每个对手处窃取」。

### 3.3 脚本与生成物

- `scripts/gen_card_data.py`：`OP_JSON` 增加两个原语；`INTEGER_KEYS` 与 `_json_params` 支持 `min` / `max`；`StealGold` 的 `target` 按字符串透传。
- `scripts/validate_docs.py`：`EFFECT_OPS`、`OP_SPEC`、`NUMERIC_KEYS` 同步；`StealGold` 的 `target` 只接受 `previous` / `next`。
- `scripts/audit_effects.py`：按需补参数白名单。
- 重新生成 `server/data/current/{cards,skills,client-content}.json`。

## 4. 文档回写

- `docs/current/product/rules/keywords-and-mechanics.md`：§2.1 回合开始顺序、§8 金币原语表。
- `docs/current/product/systems/economy-and-numbers.md`：补充基础金币发放与待发收益口径、已淘汰玩家发放。
- `docs/current/product/content/entities/{templates,skills,cards}/`：新增与改写的模板、技能、卡牌文本及索引计数。
- `docs/current/product/content/spec/template.md`：原语清单增加两个原语与 `StealTarget`。
- `docs/current/product/ui/pages/game.md`：确认招募阶段仍不展示对手，无改动时只记录未改。

## 5. 验证

| 验收项 | 命令 |
| --- | --- |
| 引擎测试 | `cargo test -p rule-engine` |
| 房间服务与端到端 | `cargo test -p room-service` |
| 静态检查 | `make lint` |
| 内容校验与生成物 | `make data-check`、`make data` |
| 全量 | `make check` |

## 6. 影响面

- `GameState` 新增两个字段并进入哈希，`combat_state_hash_matches_golden_baseline` 金标准同步更新。
- 配对在回合开始生成，`Stream::Matchmaking` 消耗时点前移；同一回合内没有其他配对消费，配对结果不变。
- 幽灵战开始写 `previous_opponent`，影响幽灵战之后的效果牌窃取与配对避让检查；被写入的幽灵已淘汰，避让检查不受影响。
- `ai-core` 目录指纹变化，旧训练权重会被拒绝加载；本任务不重训。
- 现有依赖「招募阶段 `pairings` 为空」的测试需要按新时机调整断言。
