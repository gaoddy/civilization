# 商店卡拖拽松手后引导流光消失

状态：已修复待验证

## 现象与复现

- 现象：对局招募阶段拖动一次可购买的商店卡并松手（购买、取消或落到无效区域均可），该卡卡面框体的引导流光不再滚动，只剩静态边框；下一次视图刷新重建商店卡后恢复。
- 复现：`make client-smoke SMOKE=ui_smoke` 的 `_check_shop_drag_buys` 在修复前报「商店卡拖拽松手后引导流光应保持」；无头探针确认 `ShopSlot0` 卡面 `FrameMaterial` 的 `guide` 参数在拖拽起手时由 `1.0` 变为 `0.0`。
- 触发条件：可拖拽的商店卡发起拖拽；只影响被拖的那张卡，其它商店卡与可选外圈呼吸不受影响。

## 影响范围

- 客户端对局页商店卡卡面框体的引导流光；不涉及拖拽落点、购买意图、可选外圈、协议与产品规则。

## 根因

- 所在层：`client/pages/game/minion_slot_card.gd` 的 `_get_drag_data` 与 `client/ui/base/drag_preview.gd` 的预览构造。
- 拖拽预览由 `duplicate()` 复制商店卡得到。Godot 的 `Node.duplicate()` 会让副本与源卡共享 `FrameMaterial` 的 `ShaderMaterial` 资源；副本的脚本变量不随复制保留（`drag_allowed` 回到默认 `false`，`guide` 由 `ShopCard._init` 重新设为 `true`）。
- 副本进入场景树后执行 `MinionSlotCard._ready` → `_sync_guide()` → `FrameMaterial.set_guide(preview, false)`，把共享的 `ShaderMaterial.guide` 写成 `0.0`，源卡的引导流光因此同时被关掉且不会恢复。

## 修复方案

- `client/ui/base/drag_preview.gd`：`UIDrag.preview` 在把预览卡接入树前，复制整棵子树的 `CanvasItem.material`，让预览与源卡不再共享可写材质；预览 `_ready` 的参数同步只作用于副本。
- `client/pages/game/minion_slot_card.gd`：预览生成后把 `drag_allowed` 补成与源卡一致，预览的引导流光与源卡视觉保持一致。

## 验证方式

- 失败用例（修复前失败、修复后通过）：`make client-smoke SMOKE=ui_smoke` 的 `_check_shop_drag_buys` 断言可购买商店卡拖拽松手后 `guide` 仍为开启。
- 回归点：`_check_shop_drag_buys`（购买落点、不可购买槽位、拖拽占位与取消恢复）、`_check_drag_preview_keeps_pointer`（三种卡预览定位）、`_check_board_drag_sells_over_shop_slot`、`_check_board_drag_reorders`。
- 全量：`make client-smoke SMOKE=ui_smoke`、`make client-check`。
