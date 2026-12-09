# 战斗阶段展示本人英雄主动技能

状态：已实现

## 1. 边界

- 战斗与结算阶段，本人英雄行保留全部主动技能按钮，置灰只读，次数角标与 tooltip 沿用现有样式。
- 只改客户端英雄行的可见性与禁用门控；不改服务端门控、协议字段与技能规则。战斗与结算阶段 `canUse` 仍由服务端下发为 false（`InvalidStage`）。
- 对手英雄行 `present_readonly()` 的只读样式不变。

## 2. 客户端

- `GameHeroRow` 删除 `_in_combat` 与 `set_combat_mode()`：战斗阶段不再隐藏主动技能按钮。
- `_refresh_powers()`：
  - 可见性只按本人是否淘汰决定（`button.visible = not eliminated`）。
  - 禁用门控加入阶段判断：非 `Recruit` 阶段一律禁用，再叠加 `stale` / `expired` / `target_pending` 与服务端 `canUse`。
- `game.gd` 的 `_set_combat_mode()` 只切换招募/战斗视图，不再调用英雄行的战斗模式。
- 战斗阶段的技能按钮保持 `disabled`，点击不产生意图。

## 3. 文档

- `docs/current/product/ui/pages/game.md`：战斗阶段规则、招募/战斗互斥、战斗演示状态行改为「主动技能置灰只读可见」。
- `docs/current/product/ui/interactions.md`：演示期间不可操作项中去掉主动技能隐藏，改为置灰禁用。

## 4. 验证

- 失败用例：`ui_smoke_side` 的英雄行用例在修复前断言战斗阶段技能按钮不可见；修复后改为可见且禁用。
- 回归：`ui_smoke` 的战斗演示用例同步断言保留按钮并置灰。
- 命令：`make client-smoke TESTS=ui_smoke_side`、`make client-smoke SMOKE=combat`、`make client-check TESTS=test_client_style,test_client_boundary`。
