# 排行榜列表上下滑动不跟手

状态：待验证

## 现象与复现

- 全服排行榜列表超过一屏时，触屏在行上按住上下拖动，列表不跟随手指滚动；桌面滚轮正常。
- 稳定复现：进入大厅 → 排行榜，榜单超过一屏，在任意行按住上下拖动。
- 影响环境：iOS / Android 与桌面模拟触控档位，v0.1 客户端。

## 影响范围

- 触屏用户只能从行间缝隙起手滚动，正常从行上起手无效；名次靠后的玩家难以到达。
- 不涉及服务端、数据结构与已存数据，无脏数据。

## 根因

- 所在层：客户端 UI 输入分发层。
- 位置：`client/pages/leaderboard/leaderboard.gd` 的行构建。
- 机制：整行由 `UIControls.button()` 创建的 `Button` 构成，默认 `mouse_filter = MOUSE_FILTER_STOP`；按下事件被行吞掉，未冒泡到 `ScrollContainer`，滚动区收不到起手事件，触屏拖拽不启动。
- 证据：修复前新增冒烟用例在行上模拟按下，`LeaderboardScroll.gui_input` 收不到按下并失败；图鉴卡面已有「按下 PASS + 12 像素点击阈值」的同一模式。

## 修复方案

- 新增页面级行组件 `client/pages/leaderboard/leaderboard_row.gd`（`LeaderboardRow`）：`mouse_filter = PASS` 让按下冒泡到滚动区；按按下与松手的画布位移不超过 12 像素判定点击，覆盖滚动已到边界、内容不动时仍松手在行内的情况。
- 页面改用该组件并以 `activated` 信号跳转个人主页；行高统一收敛到 `UIControls.button_height()`。
- 不改变产品规则与对外行为。

## 验证方式

- `make client-smoke SMOKE=ranked`：行按下冒泡到滚动区、轻点发出点击、顶部 16 像素拖拽不触发点击。
- `make client-check TESTS=test_client_boundary,test_client_style`。
