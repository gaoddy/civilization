# 房间准备状态图标

> 状态：已实现
> 入口：`RoomStatusIcon`，`client/pages/room/room_status_icon.gd`

## 用途

房间等待区座位格左上角的准备状态标记：已准备与未准备各一个图形，替代原先的文字胶囊。

## 属性

| 属性 | 类型 | 说明 |
| --- | --- | --- |
| `setup(value, side)` | `bool, int` | 写入准备状态与直径；`side` 省略时取 `room-seat-status-size` |
| `ready_state` | `bool` | 已准备为真；只读展示，不接收输入 |

## 变体

| 状态 | 图标 | 圆底 | 颜色 |
| --- | --- | --- | --- |
| 已准备 | `check` 圆环对勾 | 成功色 16% 圆底 | `color-success` |
| 未准备 | `pending` 圆环时钟 | `color-surface-sunken` 90% 圆底 | `color-text-muted` |

## 交互

- 不做点击，鼠标过滤为 `PASS`，悬停提示「已准备」或「未准备」。
- 图形与颜色同时表达状态，触屏端不依赖悬停；顶部 RoomMeta 的「已准备 N/8」继续提供汇总信息。

## 禁用场景

- 不用于可点击的准备按钮；准备按钮仍由 `UIControls.styled_button` 承担。
- 不叠加文字说明或第二个状态。

## 使用者

- [房间等待区](../pages/room.md)的座位格 `RoomSeatCell`，只在已加入成员的格子上渲染。
