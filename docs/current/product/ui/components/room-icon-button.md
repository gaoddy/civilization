# 房间角标图标按钮

> 状态：已实现
> 入口：`RoomIconButton`，`client/pages/room/room_icon_button.gd`

## 用途

房间等待区座位格右上角的移除成员按钮：只有图标，不显示文字。

## 属性

| 属性 | 类型 | 说明 |
| --- | --- | --- |
| `icon_name` | `String` | `Icons` 的图标语义名；房间移除使用 `remove_member` |
| `visual_side` | `float` | 图标视觉边长，构造时由第二参数写入，省略取 `room-seat-kick-size` |

点击区取 `max(visual_side, UITheme.hit_small())`，图标在点击区内居中；触屏端点击区不小于次要操作命中值。

## 状态

| 状态 | 表现 |
| --- | --- |
| 默认 | 透明底，图标 `color-text-dim` |
| 悬停 | 抬高面板底，图标 `color-text` |
| 按下 | 底色加深 |
| 聚焦 | 金色描边 |
| 禁用 | 图标 `color-text-muted` |

## 事件

继承 `Button` 的 `pressed`；不携带业务参数，由调用方绑定目标。可访问名称由调用方写入 `accessibility_name`（房间移除为「移除」）。

## 禁用场景

- 不用于带文字的常规操作按钮。
- 不在同一位置堆叠第二个动作图标。

## 使用者

- [房间等待区](../pages/room.md)的座位格 `RoomSeatCell`：房主且阶段为 `Lobby` 时，在其他成员座位右上角渲染 `Kick_<playerId>`。
