# 文明战旗管理平台

> 代码：`admin/`、`make/admin.mk`；应用栈与组件见独立仓库 Rattune
> 服务端：`admin/admin-server`；客户端：`admin/admin-app`
> 验收：`make admin-check`、`make admin-build`、`make admin-ios-build`

开发期管理工具：把 AI 训练管理与卡牌/技能浏览合并为一个应用。服务端只在本机或本人设备间使用，训练编排、卡牌数据与卡面都由 `admin-server` 提供，不再依赖 `room-service` 的开发接口。

## 1. 启动

```sh
make admin-build          # 构建 admin-server 与 admin-app
make admin-server-run     # 先 release 构建 admin-server，再启动；默认 127.0.0.1:8790
make admin-server-run ADMIN_BIND=127.0.0.1:8791   # 换绑定端口
make admin-app-run        # 先 release 构建 admin-app，再启动 macOS 客户端
```

`ADMIN_BIND` 只影响 `admin-server-run` 的监听地址；客户端要连非默认端口时，在「设置」里改服务器地址。

本机地址连接时可点「设置」页的「重启服务器」：按 endpoint 记录的 PID 结束当前 `admin-server`，再按当前地址重新拉起并自动重连，用于改完 `admin-server` 后刷新进程。只结束该 PID，训练进程在独立会话中继续运行；服务端原本未运行时等价于启动。有训练运行时拒绝重启。

本机服务地址为 `http://127.0.0.1:8790`。客户端首次启动自动连接本机；连接失败且开启自动拉起时启动 `admin/target/release/admin-server serve`。地址与访问令牌在「设置」模块修改，训练与卡牌共用同一组地址和 token。

## 2. 模块与交互

macOS 宽度 ≥760pt 时使用左侧边栏 + 工作区；iOS 与窄窗口使用顶部一级模块页签，模块内部再保留自己的二级页签。

- **训练**：一级页面为训练记录列表，顶部栏提供「刷新」与「启动训练」；「启动训练」打开底部抽屉承载启动表单，表单分「执行范围 / 参数 / 高级参数」三组。「执行范围」是一张十个阶段的表：每行勾选执行，未勾选的产物阶段就地填复用路径，非产物阶段显示「跳过」；「来源 run」芯片按 `reuse-sources` 批量带出路径并取消勾选。勾选执行与复用来源互斥；被勾选阶段依赖的未勾选产物阶段没有来源时启动前拒绝。「参数」为常用八项（RUN_ID、种子、棋盘对局数、教师演示局数、行为克隆轮数、单座位构筑局数、完整对局局数、最终评测种子）两列网格加「势函数（shaping）」选择（规则型 rule / 增强规则型 enhanced / 学习型 learned，默认 rule）；「高级参数」默认收起，含演示分片局数、每批局数、构筑评测种子、快照评测种子、锚点、特征消融与「续跑模式」（重跑本阶段 / 阶段内续训）。行级说明默认隐藏，由顶部「参数说明」芯片统一展开，每组保留一行分组说明。点击记录进入整页替换的二级页，页内两个页签为「详情」与「报告」：详情含进程、阶段时间线（阶段 / 状态 / 参数 / 备注 / 开始 / 结束）与日志，参数列按阶段列出该阶段命令实际读取的训练参数；另提供「重跑本阶段」与「从检查点续训」两个续跑按钮。报告在进入页签时读取。启动、停止、续跑与报告口径见 [AI 机器人与训练](../ai-bot-training.md)。
- **卡牌**：二级页签「卡牌 / 技能」。搜索与筛选通过接口参数发给服务端，不在本地过滤；输入变化即重新请求。桌面为列表 + 详情控制台，手机为列表下钻全屏详情，左缘右滑返回。
- **设置**：服务器地址、访问令牌、本机自动拉起、本机重启服务器、外观与连接状态。重启按钮只在回环地址显示，重启期间状态栏显示「正在重启服务器…」并暂停轮询。

外观为「系统 / 浅色 / 深色」三档，默认跟随系统，切换即时重建界面并同步原生窗口外观；选择不持久化。

## 3. 服务端接口

训练接口与卡牌接口同级挂在 `/api` 下，统一要求 `Authorization: Bearer <token>`，写操作另要求 `Content-Type: application/json`。训练接口见 [AI 机器人与训练](../ai-bot-training.md)。

| 接口 | 说明 |
| --- | --- |
| `GET /api/cards` | 卡牌索引，返回摘要列表 |
| `GET /api/cards/{id}` | 卡牌详情，含 `name`、`introduction`（英雄卡）、`display_cost` 与完整 `skills` |
| `GET /api/cards/{id}/face` | 卡面 PNG |
| `GET /api/skills` | 技能索引，返回摘要列表 |
| `GET /api/skills/{id}` | 技能详情，含 `name`、`text`、`text_golden` 与引用卡牌 |

- 卡牌筛选参数：`q`（id/中文名）、`card_type`、`era`、`subtype`、`taxon`、`level`、`scientist`、`in_shop_pool`、`play`。
- 技能筛选参数：`q`（id/中文名/文本）、`keyword`、`cost`。
- 索引不分页，返回全部命中项；响应带 `version`（内容版本）与 `locale`，未知 id 返回 `404` 与 `{"error":"not_found"}`。
- `locale` 缺省或该语言没有内容文本时回落 `zh-Hans`。
- 卡面只接受小写字母、数字与连字符的 id；目录按 `CIVILIZATION_CARD_FACE_DIR` → 仓库内 `client/assets/common/cards/faces` 取第一个存在的，未配置或无该卡面时返回 `404`。

## 4. 数据

卡牌、技能与文本来自 `server/data/current/` 下随源提交的生成物：`cards.json`、`skills.json` 与 `client-text.json`；内容版本取 `client-content.json` 的 `version`。文本生成与校验见[技术现状](../README.md)与 `make data-check`。

## 5. iOS

依赖 Rust 的 `aarch64-apple-ios` 目标（`rustup target add aarch64-apple-ios`）。打包脚本 `admin/admin-app/ios/ios-app` 复制自 Rune 仓库（MIT），不依赖本地 Rune 检出；应用清单只声明本机绝对路径的 `rattune-app`，组件库与 Rune 经其重导出，Rune rev 随 Rattune 统一。客户端经 `rattune_app::run` 启动：骨架接管令牌、安全区、启动占位与错误界面；模块与训练记录二级页走 `RattuneRouter` 页面栈。详情与报告的数据表按最小列宽横向滚动，窄屏保留全部列。

```sh
make admin-ios-build                                        # 只编译打包，不签名
make build-admin-release-to-iphone                          # 自动选第一台已连接的 iPhone
make admin-ios-device ADMIN_IOS_DEVICE=<udid>               # 指定设备
```

- bundle id 为 `com.civilization.admin`，应用名「文明战旗管理平台」，iPhone/iPad 通用。
- iOS 版包含训练与卡牌全部模块；真机通过局域网连接 Mac 上的 `admin-server`，启动时必须显式提供 `--token` 或 `ADMIN_TOKEN`（非回环监听），客户端在设置中填入 Mac 的局域网地址与令牌。
- 签名身份默认取 Keychain 中第一个 `Apple Development`；描述文件默认取 `~/Library/Developer/Xcode/UserData/Provisioning Profiles` 下最新的一个。可用 `ADMIN_IOS_SIGN`、`ADMIN_IOS_PROFILE` 覆盖。
- `admin/admin-app/ios/Info.plist` 允许 HTTP 与本地网络（`NSAllowsArbitraryLoads`、`NSAllowsLocalNetworking`），仅用于开发工具。
- 内置 `client/assets/common/fonts/NotoSansSC-Regular-subset.ttf`，启动时注册为 Han 脚本回退；iOS 系统字体回退覆盖不全，不能依赖系统字体显示中文。

## 6. 限制

- 只服务本机与本人设备，不做团队部署、公网访问、账号与权限体系；非回环监听必须带 token。
- 卡牌索引一次返回全部命中项，没有分页；当前数据量约 668 张卡、600 个技能。
- 卡面请求为整张 PNG，未做缩略图；弱网与大量切换时等待时间取决于单张大小（约 0.5 MB）。
- 平台只读卡牌与训练数据，不修改服务端、卡牌或训练产物。
- 「重启服务器」只支持本机（回环）地址，iOS 与局域网连接不显示；有 `pending` / `running` 训练时拒绝重启，endpoint 记录的监听端口与当前地址不一致时也拒绝，均返回可读错误。
- `admin/` 不参与 `make check`；用 `make admin-check` 校验，应用栈与组件在独立仓库 Rattune 内用 `make check` 校验。两者依赖同一 Rune 固定 rev，首次构建需要拉取 Rune 仓库并编译 wgpu；本机需同时 checkout Civilization 与 Rattune。
