# 对局状态块

> 状态：已实现
> 入口：`GameStatus`（`client/pages/game/game_status.gd`）

## 用途

对局河道右端的状态区域：招募期间的倒计时、悬停翻出的「结束招募」按钮与战斗期间的「战斗中」是同一组件的三种形态。

## 尺寸

| 令牌 | 桌面 | 手机 |
| --- | --- | --- |
| `river-status-width` | 120 | 96 |
| `river-height` | 44 | 30 |

宽度固定、高度取河道高度；三种形态切换不改变组件尺寸，河道内其它内容不移动。

## 形态

| 形态 | 显示 | 交互 |
| --- | --- | --- |
| 倒计时 `COUNTDOWN` | 胶囊文本：剩余 N 秒 / 等待结算 / 已结束招募 | 允许翻转时悬停切到结束招募 |
| 结束招募 `END_RECRUIT` | 与倒计时共用同一张底板；按钮叠 15% 主题金强调色 | 可用时点击发出 `end_recruit_pressed`，按下加深到 30%；不可用时叠 35% 黑、文字转 `snow-500` |
| 战斗中 `COMBAT` | 信息色胶囊「战斗中」 | 只读，不响应悬停 |

三种形态都显示同一张底板；倒计时与战斗中的文字直接压在牌面上，结束招募按钮只叠半透明强调色，不遮住牌面。缺底板贴图时按钮回退为主题主按钮。

## 事件

- `end_recruit_pressed`：倒计时形态悬停翻出且按钮可用时点击，发出一次。

## 属性

内部标签与按钮的节点名由调用方传入：招募与战斗两条河道同时存在于页面，节点名不能重复，`find_child` 才能命中当前可见的那条。

## 使用者

- 招募河道 `RecruitRiver` 的 `RecruitCountdownFlip`（内含 `RecruitTimerLabel` / `RecruitEndButton`）。
- 战斗河道 `CombatRiver` 的 `CombatStatusBlock`（内含 `CombatStatusPill`）。
- 首局引导步骤 3 通过 `RecruitEndButton` 与 `RecruitTimerLabel` 定位。

## 相关

- [组件索引](README.md)
- [对局页](../pages/game.md)
