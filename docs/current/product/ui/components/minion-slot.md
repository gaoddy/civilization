# 随从卡行基础组件

> 状态：已实现
> 入口：`client/pages/game/minion_slot_card.gd`（`MinionSlotCard`）、`minion_slot_row.gd`（`MinionSlotRow`）、`minion_slot_panel.gd`（`MinionSlotPanel`）
> 验证：`make client-smoke`（`client/tests/ui_smoke_side.gd` 的商店与棋盘结构用例）

## 用途

商店与棋盘共用的「面板 + 居中卡行 + 可拖拽随从卡」基础组件。三件套只提供几何、卡容器与拖拽起手，不判断落点、不构造意图；落点语义由各自的子类补充：

| 组件 | 角色 | 使用者 |
| --- | --- | --- |
| `MinionSlotPanel` | `PanelContainer`，面板 + 内容栈 + 居中卡行 | `SellDrop`（出售落点）、招募棋盘 |
| `MinionSlotRow` | `HFlowContainer`，居中卡行、整行宽度与拖拽占位 | `BoardDrop`（棋盘落点）、商店卡行 |
| `MinionSlotCard` | `PanelContainer`，卡容器的拖拽起手与预览 | `ShopCard`、`BoardCard` |

卡面内容不在这里：商店与棋盘仍分别用 `ShopCardFace`、`BoardCardFace` 按场景绘制。

## 外观与尺寸

- 面板静息样式取 `UITheme.panel_style("bare")`，高度固定为 `minion-card-height`；售出一类悬停态由子类覆盖样式。
- `MinionSlotCard` 自身不画背景与边框：卡面与边框只由 `CardFaceBase` 的子层承担；挂上可选外圈后卡面按 `selectable-gutter` 内缩，外圈层铺满整个卡片容器，空隙透出页面背景。
- 卡行统一 `ALIGNMENT_CENTER`、`SIZE_SHRINK_CENTER`、水平与垂直间距取 `space-md`；行宽按槽位数显式给出，避免流式容器按单卡计算导致换行。
- 卡片尺寸由调用方按 `minion-card-width` / `minion-card-height` 设置，组件不改尺寸。

## 接口

### `MinionSlotPanel`

- 构造：`MinionSlotPanel.new(row, stack_name, center_name, row_name)`；卡行可传入 `BoardDrop` 之类的子类，节点名用于测试与引导按名查找。
- 字段：`row: MinionSlotRow`、`stack: Control`（卡行之外的覆盖内容，如出售提示）、`style_variant`。
- 不处理落点；需要落点的场景由子类继承并实现。

### `MinionSlotRow`

- `clear_slots()`：清空随从卡并取消进行中的拖拽占位。
- `set_capacity(slots, keep_height := false)`：按槽位数设置整行最小宽度；`keep_height` 同时固定卡高，供棋盘保留整行落点区。
- `begin_drag_preview(card)` / `end_drag_preview()`：隐藏原卡、原位插入同尺寸透明占位，松手或取消后恢复。
- 子类可保留自己的落点与跟手预览逻辑，不与上述占位共用状态。

### `MinionSlotCard`

- 字段：`payload: Dictionary`（拖拽数据，由页面按场景写入）、`drag_allowed: bool`、`guide: bool`（是否启用引导流光）。
- 拖拽数据带视图版本 `epoch`，落点方按它判断这次拖拽是否已过期。
- 鼠标过滤固定 `PASS`：保留本卡拖拽起手与悬停详情，同时让落点继续冒泡到父级。

## 边界

- 不读 `GameStore` / `Net`，不判断阶段、金币或可购买性；门控由页面汇总后写入 `drag_allowed`。
- 不复制卡面绘制；卡面仍由 `CardFaceBase` 与各场景的 `*CardFace` 构造。
- 落点判定、插入下标、出售返还与意图提交留在 `BoardDrop` / `SellDrop` / 页面。

## 使用者

- 对局页：[game.md](../pages/game.md)
- 通用交互：[interactions.md](../interactions.md)
- 客户端技术现状：[client.md](../../../technical/client/client.md)
