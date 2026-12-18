# 增强规则型势函数

> 状态：已实现；默认口径已被[多 current 座位与按座位势函数](../2026-12-18-multi-current-shaping/technical.md)取代
> 代码：`server/crates/ai-train/src/shaping.rs`、`server/crates/ai-train/src/main.rs`

`--shaping` 新增可选取值 `enhanced`（增强规则型），在原有棋盘均值之外加入手牌、可购商店与闲置金币惩罚，用于把「刷新找效果牌」「花掉闲置金币」纳入 `γΦ(s') − Φ(s)` 塑形奖励。

## 1. 公式

```
board = mean(board[i].value)                                   # [-1, 1]
hand  = mean(max(hand[i].value, 0))                            # [0, 1]
shop  = mean(shop_buyable[i] * max(shop[i].value, 0))          # [0, 1]
gold  = (obs.gold / 10).clamp(0, 1)
idle  = gold * (1 - clamp(hand + shop, 0, 1))

Φ = 0.60 * board + 0.15 * hand + 0.15 * shop - 0.10 * idle
```

- 权重常量见 `ENHANCED_*_WEIGHT`；绝对值之和为 1，Φ 始终落在 `[-1, 1]`。
- `uses_unablated_observation()` 返回 `true`：读数依赖 `Slot::value`，消融臂下仍读未消融观测。
- 本需求实现时默认口径为 `enhanced`；自[多 current 座位与按座位势函数](../2026-12-18-multi-current-shaping/technical.md)起，`--shaping` 接受势函数列表，内置默认为 `enhanced,rule,learned`。
- 管理端：`RunParams` 增加 `shaping`（当时为单值，缺省 `enhanced`），完整对局阶段命令固定传 `--shaping`；客户端启动表单增加「势函数（shaping）」芯片选项与口径说明。后续该字段改为列表、芯片改为多选，见上述新需求。

## 2. 行为口径

- 手牌正价值以全部手牌槽求均值；打出手牌会降低手牌项，由棋盘/商店项权衡。
- 商店项只计 `shop_buyable` 为真的槽位；刷新把差商店换成好商店时势上升，闲置金币减少同时降低惩罚。
- 没有可用手牌与可购商店时，剩余金币按 `0.10 * gold / 10` 扣势；有足够手牌/商店选项时惩罚归零。

## 3. 测试

- `shaping.rs` 单测覆盖：加权公式、刷新差商店→好商店势上升、无选项时闲置金币扣势、有选项时惩罚消失、范围 `[-1, 1]`、无需权重、读取未消融观测、`ShapingKind` 解析与默认值。
- 本次只做单测与编译验证，不跑训练；是否切换默认口径需按探针口径另行验证。
- 命令：`make ai-check`、`cargo test -p ai-train --features ai-train/train --lib shaping::tests`。
