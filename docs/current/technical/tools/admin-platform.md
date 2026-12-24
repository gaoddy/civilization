# 文明战旗管理平台

> 代码：`admin/`、`make/admin.mk`；应用栈与组件见独立仓库 Rattune
> 服务端：`admin/admin-server`；客户端：`admin/admin-app`
> 验收：`make admin-check`、`make admin-build`、`make admin-ios-build`

开发期管理工具：把 AI 训练管理与卡牌/技能浏览合并为一个应用。服务端只在本机或本人设备间使用，`admin-server` 提供卡牌数据与卡面，不再依赖 `room-service` 的开发接口；训练编排与训练 REST 接口由 `server/crates/train-orchestrator` 的常驻执行管理者（`train-orchestrator serve`，默认 `127.0.0.1:8791`）独占，`admin-server` 只把训练路由转发给它，并在它未运行时按需自动拉起。

## 1. 启动

```sh
make admin-build          # 构建 admin-server、admin-app、执行管理者 train-orchestrator 与 release 版 ai-train
make admin-server-run     # 先 release 构建 admin-server、train-orchestrator 与 ai-train，再启动；默认 127.0.0.1:8790
make supervisor-run       # 前台启动执行管理者；日常由 admin-server 与命令行自动拉起
make train-orchestrator-run CONFIG=<参数 JSON>  # 命令行向执行管理者提交训练，提交后立即返回
make admin-server-run ADMIN_BIND=127.0.0.1:8791   # 换绑定端口
make admin-app-run        # 先 release 构建 admin-app，再启动 macOS 客户端
```

`ADMIN_BIND` 只影响 `admin-server-run` 的监听地址；客户端要连非默认端口时，在「设置」里改服务器地址。执行管理者监听地址见 `output/admin/supervisor.json`，单实例锁为 `output/admin/supervisor.lock`，自身日志写 `output/logs/admin/supervisor.log`。

本机地址连接时可点「设置」页的「重启服务器」：按 endpoint 记录的 PID 结束当前 `admin-server`，再按当前地址重新拉起并自动重连，用于改完 `admin-server` 后刷新进程。只结束该 PID，训练由独立常驻的执行管理者继续推进；服务端原本未运行时等价于启动。有训练运行时拒绝重启。训练任务执行管理见 [训练任务执行管理](../../../versions/v0.2/update/2026-12-17-train-job-manager/technical.md)。

服务端监听 `http://127.0.0.1:8790`。客户端默认地址为 `http://mac.sgponte:8790`（Surge Ponte 本机别名，经 Ponte 转发到本机 `127.0.0.1:8790`），首次启动自动连接；`mac.sgponte` 与回环地址同等待遇：自动读取本机 `output/admin/endpoint.json` 的令牌（不用手填）、连接失败且开启自动拉起时启动 `admin/target/release/admin-server serve`（绑定 `127.0.0.1:8790`），并显示「重启服务器」。地址与访问令牌在「设置」模块修改，训练与卡牌共用同一组地址和 token；两者保存在本机偏好中并在启动时恢复，点「保存」写入偏好、提示「已保存」并立即重连，未点保存的草稿不落盘。

## 2. 模块与交互

宽屏（macOS 与 iPad 常规及以上宽度）使用侧边栏加工作区：侧边栏顶部为品牌、中间为训练 / 卡牌 / 设置入口（图标加文案）、底部为连接状态；紧凑屏（iPhone 与窄分屏）使用底部导航加页面。自适应导航由 Rattune 应用栈的 `RattuneAdaptiveNav` 统一提供，应用不写平台条件分支。模块内部再保留自己的二级页签。页面内容横向居中并限制最大宽度：训练与设置为 720–880，卡牌 1180；三页都以页头开场（大标题、副标题与右侧操作），紧凑屏操作排到标题下方并换行；列表用细线分隔，详情与表单按分区排布；外边距随档位收紧。

- **训练**：一级页面为训练记录列表，页头提供「刷新」与「启动训练」；「启动训练」打开抽屉：紧凑屏贴底占满宽度，宽屏居中限宽。抽屉标题栏为「左取消、标题居中、右侧参数说明与主按钮启动训练」；标题栏下方一行是 RUN_ID 与参数预设（默认 / 快速诊断），主体是十张阶段卡片：每张卡片用开关决定本次是否执行，启用时在卡片内编辑该阶段用到的参数（种子、每批局数、特征消融这类共用参数在各卡片里同步），停用时显示「旧数据」候选，从服务端维护的列表里选一份旧产物，不能手填路径。构筑卡片另含对手池、holdout 比例、快照/评测间隔、快照评测种子、combat 场数、奖励塑形与英雄抽样，参数写入 `run-meta.json` 并原样透传给 `train-recruit`。完整对局、快照评选与最终评测卡片另含「座位策略」文本参数（分号分隔的 `座位=策略[,策略...]`，座位 0..7，策略支持 current/league/heuristic/weak_greedy/random，可写多个候选；默认预设显式写满 8 个座位：`0=current;1=current;2=current;3=heuristic;4=league;5=league;6=league;7=league`），写入 `run-meta.json` 的 `seat_strategies` 并由编排器透传给对应阶段的 `--seat-strategy`，覆盖全部座位（含轮换学习者）。参数项一行一个：标签在左、控件占满剩余宽度，不并排。三种状态为执行 / 复用旧数据 / 跳过；被启用阶段依赖的停用产物阶段没有旧数据时启动前拒绝，启用与旧数据互斥。参数说明默认收起，由标题栏「参数说明」统一展开。启动失败时抽屉保持打开，错误提示显示在抽屉标题栏下方，不依赖抽屉后的列表页。点击记录进入整页替换的二级页，页头只显示返回、run 编号与操作，不显示运行状态；页内两个页签为「详情」与「报告」：详情在工作区宽度达到 760 时左右分栏、否则整页滚动上下排布（概要卡片、完整阶段时间线与固定高度的日志区依次排列，日志区内部独立滚动）：宽屏左栏顶部是「运行概况」卡片（当前阶段、进度、已用时长、默认续跑）与「进程占用」卡片（进程、PID、CPU、内存、磁盘剩余；磁盘剩余为训练产物所在文件系统的当前可用空间，随轮询刷新），两卡在窄工作区上下、宽工作区并排，固定显示；其下是阶段时间线区域，独立滚动，每个阶段一张卡片，标题行左侧阶段名、右侧状态，运行中的阶段以主色边框和标题高亮；卡片内依次是阶段用途说明、运行中进度行（数值 + 进度条，数据来自详情接口的 `stages[].progress`，无进度数据时不显示）、参数描述（按阶段列出该阶段命令实际读取的训练参数）、参数逐项解释、开始/结束时间（从月份开始显示，如 `12-16 19:46:35`）与备注；右栏日志占满内容区高度，独立滚动并在日志内容更新时跟随末尾，显示最近 200 行并列出来：阶段边界行（`===` 开头）主色、错误行危险色、`进度[...]` 行正文色、其余弱化，支持逐行拖选、点「复制」一键复制完整日志尾部；运行中每 2 秒轮询详情与日志，时间线随最新状态刷新。另提供「重跑本阶段」与「从检查点续训」两个续跑按钮，以及「删除」：弹确认框，确认后删除该 run 的产物与日志并回到列表，运行中或被其他 run 复用时由服务端拒绝并在页内提示。报告在进入页签时读取：自上而下为筛选区（数据源、按数据源区分的角色筛选与有效局数）、五张总览指标卡（有效局数、平均名次、第一名率、前四率与评测锚点优势，均值由英雄统计按局数加权）、可切换六项指标的曲线：对局指标（平均名次、前四率、第一名率）按角色从当前数据源的对局明细聚合（按对局序号自动分桶，训练源按 `episode_index` 排序；全部角色时每个角色一条曲线，选中角色只画该角色），训练指标（熵、学习率、梯度）来自 `full-game/run/metrics.jsonl`，为单条曲线且不随角色筛选变化，以及六个分组页签（英雄名次、冠军随从、阵容组合、随从统计、座位经济、冠军历史）：英雄名次、冠军随从、随从统计与座位经济为可排序表格，阵容组合与冠军历史直接用卡面缩略图展示阵型（进入分组时按需加载卡面，缺卡面时以卡名占位；卡面左下角以 chip 展示攻击、右下角以 chip 展示生命，卡下显示「英文原名（中文名）」以及星级/金色与关键词），其他信息仍以文字摘要呈现；比例以百分比展示，缺失字段按空值处理，经济分位表放在座位经济分组内。启动、停止、续跑、删除、复用与报告口径见 [AI 机器人与训练](../ai-bot-training.md)。
- **卡牌**：二级页签「卡牌 / 技能」。搜索与筛选通过接口参数发给服务端，不在本地过滤；输入变化即重新请求。常规及以上宽度为列表 + 详情控制台（常规档列表收窄并隐藏 id 列），紧凑屏为列表下钻全屏详情，左缘右滑返回。
- **设置**：服务器地址、访问令牌、保存、连接、本机自动拉起、本机重启服务器、外观、主题与连接状态。「保存」写入本机偏好并立即重连，成功后在设置页内显示「已保存」反馈；「连接」只重连不保存。本机自动拉起与重启服务器只在 macOS 显示（重启还需本机地址含 `mac.sgponte` 别名），重启期间状态栏显示「正在重启服务器…」并暂停轮询。

外观为「系统 / 浅色 / 深色」三档，默认跟随系统，切换即时重建界面。主题为 Rattune 二十套预设（石墨、月白、黛蓝……，展示顺序同 `RattunePreset::ALL`），以自动换行的芯片网格呈现并显示当前主题名与简介；主题与外观都按 `theme` / `appearance` 偏好键持久化，启动时恢复，未知取值回落默认（石墨 / 系统）。令牌与样式表按当前主题与解析后的明暗从 `RattuneTokens::from_theme` / `RattuneStylesheet::from_theme` 装配。

客户端源码按 Rattune 仓库的应用文件规范（`docs/ai/technical/app-stack/file-convention.md`）组织：`src/components/` 放全局组件，一页一个目录 `src/pages/<page>/`（`mod.rs` 页面入口、`ui.rs` 只读状态并派发 Action、`data.rs` 页面状态与 Action），跨页数据服务与共享状态在应用根。约束检查在 `admin-app/tests/convention.rs`，随 `make admin-check` 执行。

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

依赖 Rust 的 `aarch64-apple-ios` 目标（`rustup target add aarch64-apple-ios`）。打包脚本 `admin/admin-app/ios/ios-app` 复制自 Rune 仓库（MIT），不依赖本地 Rune 检出；应用清单只声明本机绝对路径的 `rattune-app`，组件库与 Rune 经其重导出，Rune rev 随 Rattune 统一。客户端经 `rattune_app::run` 启动：骨架接管令牌、安全区、启动占位与错误界面；三个模块是 `RattuneTabPage` 的三个 Tab 栈，经 `RattuneAdaptiveNav` 按宽度渲染为侧边栏加工作区或底部导航加页面，训练记录二级页压在训练模块的栈上。详情与报告的数据表按最小列宽横向滚动，窄屏保留全部列。

```sh
make admin-ios-build                                        # 只编译打包，不签名
make build-admin-release-to-iphone                          # 自动选第一台已连接的 iPhone
make admin-ios-device ADMIN_IOS_DEVICE=<udid>               # 指定设备
```

- bundle id 为 `com.civilization.admin`，应用名「文明战旗管理平台」，iPhone/iPad 通用。
- iOS 版包含训练与卡牌全部模块；真机通过局域网连接 Mac 上的 `admin-server`，启动时必须显式提供 `--token` 或 `ADMIN_TOKEN`（非回环监听），客户端在设置中填入 Mac 的局域网地址与令牌并点「保存」；保存后地址与令牌在本地偏好中恢复，iOS 不显示本机自动拉起与重启服务器。
- 签名身份默认取 Keychain 中第一个 `Apple Development`；描述文件默认取 `~/Library/Developer/Xcode/UserData/Provisioning Profiles` 下最新的一个。可用 `ADMIN_IOS_SIGN`、`ADMIN_IOS_PROFILE` 覆盖。
- `admin/admin-app/ios/Info.plist` 允许 HTTP 与本地网络（`NSAllowsArbitraryLoads`、`NSAllowsLocalNetworking`），仅用于开发工具。
- 内置 `client/assets/common/fonts/NotoSansSC-Regular-subset.ttf`，启动时注册为 Han 脚本回退；iOS 系统字体回退覆盖不全，不能依赖系统字体显示中文。

## 6. 限制

- 只服务本机与本人设备，不做团队部署、公网访问、账号与权限体系；非回环监听必须带 token。
- 卡牌索引一次返回全部命中项，没有分页；当前数据量 674 张卡、608 个技能。
- 卡面请求为整张 PNG，未做缩略图；弱网与大量切换时等待时间取决于单张大小（约 0.5 MB）。
- 平台只读卡牌与训练数据，不修改服务端、卡牌或训练产物。
- 「重启服务器」只支持本机（回环）地址，iOS 与局域网连接不显示；有 `pending` / `running` 训练时拒绝重启，endpoint 记录的监听端口与当前地址不一致时也拒绝，均返回可读错误。
- `admin/` 不参与 `make check`；用 `make admin-check` 校验，应用栈与组件在独立仓库 Rattune 内用 `make check` 校验。两者依赖同一 Rune 固定 rev，首次构建需要拉取 Rune 仓库并编译 wgpu；本机需同时 checkout Civilization 与 Rattune。
- Rune 不携带 vendored 包，下游清单不需要 `[patch.crates-io]`；`admin/` 不直接依赖 `rune`，Rune rev 由 Rattune 的 `rattune-rune` 统一。Rattune 更新后升 `rattune-app` 依赖并跑 `make admin-check`。
