# default 页面背景

> 状态：已实现
> 范围：经典包 9 个页面的外层氛围图与结构框架图。每个页面结构不同，prompt 与分区位置分别放在 `pages/<page>/README.md`；对局页的分区材质与手牌卷轴见 [game/README.md](game/README.md)。

## 参数

| 项 | 取值 |
| --- | --- |
| 平台 | desktop / pad / phone |
| 成品尺寸 | 氛围图 512×512；结构框架桌面/平板 1280×720，手机大厅与对局 960×540 |
| 出图画布 | 氛围图 `1:1`、`quality=2K`；结构框架 `16:9`、`quality=2K`（2816×1584） |
| 内容位置 | 每页目录的「分区位置」；取 `make ui-wireframe PAGE=<页面>` 的实测矩形 |
| 绿幕/拼图 | 纯绿 `#00ff00` 底出图，抠绿后严格按目标尺寸裁剪，不拼版 |
| 成品路径 | `client/assets/{desktop,pad,phone}/ui/bg/` |
| 后处理 | `sips -z <高> <宽>` 不裁切；`make asset-compress`、`make client-import` |
| 状态 | 已实现 |

## 1. 页面索引

默认包 9 页均已生成；对局页的结构框架即分区材质，与氛围图、手牌卷轴合并成文。

| 页面 | 目录 | 状态 |
| --- | --- | --- |
| 登录 | [`login/`](login/README.md) | 已生成 |
| 大厅 | [`lobby/`](lobby/README.md) | 已生成 |
| 房间等待区 | [`room/`](room/README.md) | 已生成 |
| 对局 | [`game/`](game/README.md) | 已生成 |
| 结算 | [`result/`](result/README.md) | 已生成 |
| 卡牌图鉴 | [`gallery/`](gallery/README.md) | 已生成 |
| 排行榜 | [`leaderboard/`](leaderboard/README.md) | 已生成 |
| 个人主页 | [`profile/`](profile/README.md) | 已生成 |
| 账号 | [`account/`](account/README.md) | 已生成 |

- 软件背景是独立任务，见 [`software-bg/`](software-bg/README.md)。

## 2. 已知偏差

- 排行榜内层图多出一条约 15% 高度处的装饰横线，落在列表区上部；重出时收紧「top 6 percent + 3 percent」。
- 卡牌图鉴、账号的内层图在底角有小型装饰框，属可接受的点缀。
- 大厅桌面内层图（目测）：左侧大框比控件区整体内缩约 3pp，右列比控件窄约 1–2pp，底部没有单独横条；重出时收紧「left 66 percent」与「bottom 7 percent」。
- 大厅手机档位与对局页按设备档位单独取图；其余页面在 960×540 下由 1280×720 等比缩放，偏差约 1% 以内。

## 3. 验收

- 每页与 `make ui-wireframe PAGE=<页面>` 的实测矩形对照，偏差超过约 2% 时重出。
- 三端为独立出图，不通过缩放其他档位替代。
- 出图后执行 `make asset-compress` 与 `make client-import`。
