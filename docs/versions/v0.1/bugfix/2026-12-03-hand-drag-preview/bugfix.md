# 手牌拖拽原卡残留，需目标的效果牌同时出现弧线与跟手卡牌

状态：已修复待验证

## 现象与复现

- 把手牌拖向棋盘时，原手牌位置仍显示该卡，指针下另有一张跟手卡牌，同一张卡出现两份。
- 拖动需要目标的效果牌时，指针下跟着一张卡牌，同时瞄准层画出指向目标的弧线，两种表达叠加。
- 招募阶段稳定复现，桌面与触控端一致。

## 影响范围

- 客户端对局页的手牌拖拽表现；不涉及落点判定、意图发送、协议与产品规则。

## 根因

- 所在层：`client/pages/game/hand_card.gd` 的 `_get_drag_data`。
- 手牌拖拽统一走 `UIDrag.preview` 生成 `duplicate()` 预览，但从未隐藏发起拖拽的原卡：草稿位由原卡占着，指针处再由预览卡跟手，形成两份。
- 需要目标的效果牌同样生成跟手预览，而 `GameAimLayer` 已为这类拖拽绘制瞄准弧线，缺少「有弧线时不出预览卡」的互斥。

## 修复方案

- `hand_card.gd`：需要目标且服务端下发候选的效果牌不再设置拖拽预览，由瞄准层只画箭头，原卡保留作为弧线起点。
- `hand_card.gd`：其余手牌生成预览后隐藏原卡，松手或取消时在 `NOTIFICATION_DRAG_END` 恢复可见。

## 验证方式

- 失败用例（修复前失败、修复后通过）：
  - `_check_effect_drag_aim_visual`：需要目标的效果牌拖拽时无 `DragPreview`，原卡保持可见，瞄准层进入 `DRAG`。
  - `_check_hand_drag_drops_on_board_blank`：手牌拖起后原卡不可见，松手后恢复可见。
- 回归用例：`_check_drag_preview_keeps_pointer`（含取消后恢复可见）、`_check_hand_drag_board_preview`、`_check_effect_drag_drops_on_hand_minion`。
- `make client-smoke SMOKE=ui_smoke`。
