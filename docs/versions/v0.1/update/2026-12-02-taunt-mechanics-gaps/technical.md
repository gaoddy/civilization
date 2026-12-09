方案已实施

# 嘲讽缺口补齐与敌方效果牌结算 技术方案

状态：已确认
关联需求：[R-CONT-DATA-057 嘲讽缺口补齐与敌方效果牌结算](../../../../requirements/taunt-mechanics-gaps.md)

## 1. 边界

- 改规则引擎：新增移除关键词原语、待结算效果牌通道与对应写回。
- 改内容数据：新增 2 个模板、3 个技能、3 张卡（固守复用现有 `on-play-keyword-single`）。
- 改校验与生成脚本、规则与内容文档。
- 不改协议、客户端代码与目标选择交互。

## 2. 规则引擎

### 2.1 关键词移除

`server/crates/rule-engine/src/effects/mod.rs`：

```rust
pub enum Op { /* ... */ RemoveKeyword }

pub struct RemoveKeywordParams {
    pub keyword: KeywordSpec,
    pub duration: Option<Duration>,
}
```

- `effects/parse.rs` 登记 `RemoveKeyword`。
- `effects/validate.rs`：`keyword` 必填；`duration` 只允许 `permanent` / `combat`；不属于光环原语。
- `state.rs`：`MinionInstance` 新增 `pub revoked: Vec<(String, Duration)>`，`new` 置空。
- `effects/exec.rs`：执行时对目标调用 `record_revoke(minion, name, duration)`；同名保留更长时长；`Instant` 不落盘，与 `record_grant` 同口径。
- `combat.rs`：
  - `keyword_set` 在并入卡面与 `granted` 后，移除 `revoked` 中时长不是 `Instant` 的名字。
  - `keywords_without_aura` 同样过滤。
- `settle.rs`：
  - 光环折叠时跳过已 `revoked` 的关键词，避免 `granted` 账本出现无意义的失效条目。
  - `write_back_persistent` 把克隆中 `permanent` 的 `revoked` 并入持久实例；`combat` 不写回。
  - `clear_combat_duration` 清除 `combat` 时长的 `revoked`。
- `hash.rs`：哈希 `revoked`。
- `view.rs`：关键词读取走 `keyword_set`，不新增字段。

语义：移除是压制。卡面、`granted`、光环三种来源的同一关键词全部失效；移除后再次获得也不恢复；实例离开棋盘后记录消失。

### 2.2 效果牌敌方目标延迟

`state.rs`：

```rust
pub struct PendingEffectCard {
    pub seat: Seat,
    pub card_id: String,
    pub level_override: Option<u8>,
}
```

`GameState` 新增 `pub pending_effect_cards: Vec<PendingEffectCard>`。

- `recruit.rs`：效果牌完成己方结算后，若卡面存在选择器指向敌方的 `OnPlayEffect` 效果，登记一条待结算记录。判定用现有 `is_enemy_selector`。
- `combat.rs`：`CombatSetup` 新增 `attacker_pending_effects` 与 `defender_pending_effects`（`&'a [PendingEffectCard]`）。
- `effects/exec.rs`：`fire_combat_start` 在英雄被动之后、随从 `OnCombatStart` 之前，按 `[first, 1-first]` 逐张结算待结算卡；只执行该卡 `OnPlayEffect` 中敌方选择器的效果，己方部分不重放。
- `settle.rs`：
  - `resolve_real` 把攻守双方该座位的待结算列表传入 `CombatSetup`。
  - `resolve_ghost` 只传落单座位的列表，幽灵侧为空。
  - `resolve_settle` 与 `pairings` 同时清空 `pending_effect_cards`。
- `hash.rs`：哈希 `pending_effect_cards`（座位、卡 id、星级覆盖）。
- 随机数沿用战斗随机流；打出时敌方列表为空，不消耗随机数，战斗开始时才消耗。

### 2.3 测试

新增 `server/crates/rule-engine/tests/remove_keyword.rs` 与 `pending_effect_cards.rs`：

- 移除卡面嘲讽、授予嘲讽、光环嘲讽；移除后再次授予仍不恢复。
- 永久移除跨回合保持，`combat` 移除在回合结束恢复。
- 待结算效果只在战斗开始时生效，只作用于配对对手，不重复结算己方部分。
- 回合结束后待结算清空，状态哈希稳定。
- 幽灵战对幽灵阵容生效，不改变玩家持久棋盘。
- 现有 `make test`、`make lint` 全绿。

## 3. 内容数据

### 3.1 模板

| id | trigger | op | selector | text |
| --- | --- | --- | --- | --- |
| on-death-keyword-single | OnDeath | GrantKeyword | friendly:single | 亡语：使一个友方随从获得{keyword}{duration.suffix} |
| on-play-effect-remove-keyword-single | OnPlayEffect | RemoveKeyword | friendly:single | 使一个友方随从失去{keyword.name}{duration.suffix} |

固守复用现有 `on-play-keyword-single(keyword=taunt,duration=permanent)`。

### 3.2 技能

| id | keyword | template |
| --- | --- | --- |
| trigger-friendly-permanent-taunt-effect | — | on-play-keyword-single(keyword=taunt,duration=permanent) |
| deathrattle-friendly-taunt-until-turn-end | deathrattle | on-death-keyword-single(keyword=taunt,duration=combat) |
| trigger-friendly-taunt-removal | — | on-play-effect-remove-keyword-single(keyword=taunt,duration=permanent) |

### 3.3 卡牌

| id | 名称 | 类型 | 星级 | 时代 | 费用 | 攻/血 | taxon | 玩法 | skills |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| hold-fast | 固守 | effect | 2 | classical | 1 | — | military | mammal、reptile | trigger-friendly-permanent-taunt-effect |
| rearguard | 殿军 | minion | 3 | feudal | — | 3/5 | hominidae | mammal | deathrattle-friendly-taunt-until-turn-end |
| disarm | 卸甲 | effect | 2 | classical | 1 | — | military | mammal、reptile | trigger-friendly-taunt-removal |

- `rearguard` 的 `subtype` 为 `unit`。
- 每张卡补 `## 出处`、`## 设计说明`；效果牌补 `## 效果`。
- 卡牌、技能、模板 README 索引同步。

### 3.4 脚本

- `scripts/gen_card_data.py`：`OP_JSON` 增加 `"RemoveKeyword": "remove_keyword"`。
- `scripts/validate_docs.py`：`EFFECT_OPS` 增加 `RemoveKeyword`；`OP_SPEC` 增加 `"RemoveKeyword": ({"keyword"}, {"duration"}, set())`。
- `scripts/audit_effects.py`：沿用通用检查，无需新增白名单。
- 生成物：`server/data/current/{cards,skills,client-content}.json`、`client/text/zh_CN.csv`。

## 4. 文档回写

- `docs/current/product/rules/keywords-and-mechanics.md`：新增「关键词移除」小节；§2.7 补充效果牌待结算效果的顺序。
- `docs/current/product/rules/core-rules.md`：§4.4 效果牌敌方目标的结算时点。
- `docs/current/product/content/spec/card.md`：敌方目标延迟范围改为「战吼与效果牌」。
- `docs/current/product/content/spec/template.md`：原语清单增加 `RemoveKeyword`。
- `docs/current/product/content/data-overview.md` 与卡牌索引计数。

## 5. 验证

| 验收项 | 命令 |
| --- | --- |
| 引擎测试 | `cargo test -p rule-engine` |
| 迁移与端到端 | `cargo test -p room-service --test e2e` |
| 静态检查 | `make lint` |
| 内容校验 | `python3 scripts/validate_docs.py`、`make data-check-content` |
| 文档与生成物 | `make docs-render`、`make data` |
| 全量 | `make check` |

## 6. 影响面

- `server/data/current/*.json` 与 `client/text/zh_CN.csv` 重新生成；新增文案需要重跑字体子集时按 `make font-subset` 处理。
- `ai-core` 目录指纹变化，旧训练权重会被拒绝加载；本任务不重训。
- 现有敌方目标效果牌行为变化需要在版本更新说明中列出。
