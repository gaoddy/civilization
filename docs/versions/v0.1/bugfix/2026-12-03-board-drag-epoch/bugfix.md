# 棋盘换位拖拽被无关视图广播打断，落点弹回并二次位移

状态：已修复待验证

## 现象与复现

- 招募阶段拖动棋盘随从换位时，透明占位不跟随指针，松手后卡片先弹回原位、再跳到落点。
- 拖动过程中棋盘卡被整块重建，被拖卡片重新可见，与跟手的拖拽预览同时出现，卡面动效随每次重建重放。
- 8 人局（含 7 个机器人）稳定复现：机器人每执行一个意图，服务端向全部座位广播 `StateUpdate`，客户端随即重建棋盘并推进 `epoch`。

## 影响范围

- 客户端对局页的棋盘换位与出售拖拽；手牌、商店拖拽共用同一 `epoch`，同样会被无关广播作废，但它们的占位会在下一帧自动重建，表现为落点偶发不生效。
- 不涉及协议、卡牌数据与产品规则。

## 根因

- 所在层：客户端对局页的视图刷新语义（`client/pages/game/game.gd`）。
- 服务端每个意图（含机器人）都向全部座位下发 `StateUpdate`（`server/crates/room-service/src/game.rs` 的意图处理：私有意图也会改变公开摘要）。
- 客户端把每一封 `StateUpdate` 都当成「本人视图已变」：`_refresh` 无条件 `_view_epoch += 1`，招募视图随即 `UIControls.clear()` 重建整块棋盘。
- 机制：重建销毁拖拽占位与被隐藏的原卡，`BoardDrop._process` 判定节点失效后 `end_drag()` 取消预览，占位不再跟手；重建出的同一张卡恢复可见，与拖拽预览重叠；同时 `epoch` 已被推进，落点回调按 `epoch != _view_epoch` 判为过期，不发出意图。
- 落点成立后 `_drop_data` 先 `end_drag()` 恢复原顺序，等服务端回包再重建，形成「弹回原位 → 跳到落点」的二次位移。

## 修复方案

- `game.gd`：`epoch` 改由本人可操作视图的指纹决定（`self`、阶段、回合、棋盘容量、旧视图、倒计时归零、待选、连接、已结束招募）；其它座位的公开摘要更新不推进 `epoch`。
- `game_recruit_view.gd`：`epoch` 未变时不重建棋盘，保留现有节点与进行中的拖拽。
- `board_drop.gd`：落点成立时把预览顺序就地提交（被拖卡片落到占位当前位置并恢复可见），不再退回原顺序；快速松手时先把占位挪到判定下标，保证本地顺序与发出的 `toIndex` 一致。

## 验证方式

- 失败用例（修复前失败、修复后通过）：
  - `_check_board_drag_survives_public_update`：拖拽中其它座位 `boardCount` 变化后，拖拽仍有效、棋盘卡不被重建、落点仍产生一条 `RearrangeBoard`。
  - `_check_board_drag_commits_order_on_drop`：落点后棋盘立即按预览顺序排列。
- 回归用例：`_check_drag_cancelled_after_view_rebuild`（本人手牌清空后旧拖拽数据失效）、`_check_board_drag_reorders`、`_check_board_drag_sells_over_shop_slot`、`_check_hand_drag_board_preview` 等。
- `make client-check`、`ui_smoke`、`ui_smoke_layout/combat/touch/era/guide`。
