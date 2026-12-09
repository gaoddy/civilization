# greece_marble 页面背景

> 状态：待生成
> 范围：古希腊包 9 个页面的外层氛围图与结构框架图。每个页面结构不同，prompt 与分区位置分别放在 `pages/<page>/README.md`；对局页的分区材质与手牌卷轴见 [game/README.md](game/README.md)。

## 参数

| 项 | 取值 |
| --- | --- |
| 平台 | desktop / pad / phone |
| 成品尺寸 | 氛围图 512×512；结构框架桌面/平板 1280×720，手机大厅与对局 960×540 |
| 出图画布 | 氛围图 `1:1`、`quality=2K`；结构框架 `16:9`、`quality=2K`（2816×1584） |
| 内容位置 | 每页目录的「分区位置」；取 `make ui-wireframe PAGE=<页面>` 的实测矩形 |
| 绿幕/拼图 | 纯绿 `#00ff00` 底出图，抠绿后严格按目标尺寸裁剪，不拼版 |
| 成品路径 | `client/assets/packs/greece_marble/{desktop,pad,phone}/ui/bg/` |
| 后处理 | `sips -z <高> <宽>` 不裁切；`make asset-compress`、`make client-import` |
| 状态 | 待生成 |

## 1. 页面索引

对局页的氛围图与结构框架已随资源包落盘；其余 8 页待生成，客户端页面背景接入前不生效。

| 页面 | 目录 | 状态 |
| --- | --- | --- |
| 登录 | [`login/`](login/README.md) | 待生成 |
| 大厅 | [`lobby/`](lobby/README.md) | 待生成 |
| 房间等待区 | [`room/`](room/README.md) | 待生成 |
| 对局 | [`game/`](game/README.md) | 已生成 |
| 结算 | [`result/`](result/README.md) | 待生成 |
| 卡牌图鉴 | [`gallery/`](gallery/README.md) | 待生成 |
| 排行榜 | [`leaderboard/`](leaderboard/README.md) | 待生成 |
| 个人主页 | [`profile/`](profile/README.md) | 待生成 |
| 账号 | [`account/`](account/README.md) | 待生成 |

- 软件背景是独立任务，见 [`software-bg/`](software-bg/README.md)。

## 2. 材质词

| 角色 | 取值 |
| --- | --- |
| 纸面 | 见[套图总 prompt](../master.md) §2 |
| 夜空 | 见[套图总 prompt](../master.md) §2 |
| 外缘装饰 | 见[套图总 prompt](../master.md) §2 |
| 强调色 | 大理石纹与青铜金细线 |

每页的完整 prompt 已写进页面目录，材质词只在本表与 `master.md` 维护一份。

## 3. 验收

- 每页与 `make ui-wireframe PAGE=<页面>` 的实测矩形对照，偏差超过约 2% 时重出。
- 三端为独立出图，不通过缩放其他档位替代。
- 出图后执行 `make asset-compress` 与 `make client-import`。
