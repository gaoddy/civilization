# 文明战旗

## Runbook

本项目遵循 [YongChun](https://github.com/gaoddy/YongChun) 仓库的 runbook。

- 场景与必读对应见 [runbooks/index.md](https://github.com/gaoddy/YongChun/blob/main/runbooks/index.md)；修改代码、文档或配置前按场景读取对应 runbook。
- Claude Code 命令层通过公开 marketplace 使用：`/plugin marketplace add gaoddy/YongChun` 后安装插件 `yongchun`；本地开发可用 `claude --plugin-dir <YongChun 本地路径>`。项目内不复制 runbook 或命令文件。
- 项目特有场景在本文件补充入口，指向上述 runbook；runbook 与本文件冲突时以 runbook 为准，并修正本文件。

## 协作原则

1. 使用中文，结论先行：先给结果或判断，再给必要依据；过程更新控制在 1–2 句。
2. 修改类任务按声明的 runbook 判定场景并直接执行，不反问是否走流程。
3. 先查仓库事实，只对无法查证的关键歧义提问；产品规则、验收标准与方案取舍不明确时先确认再动手。
4. 用户当轮限定的范围与边界优先于默认流程；推送、部署与发版只在明确要求时执行。
5. 文档与流程手册留在 runbook 仓库，本文件只保留项目事实与项目独有规则。
6. 文档遵循 [文档写作原则](https://github.com/gaoddy/YongChun/blob/main/runbooks/docs/docs-writing.md)：言简意赅、不重复、不冲突、多引用、做好索引；本文件不复制写作细节。
7. Rune app 优先使用独立仓库 Rattune（`/Users/gaoddy/Projects/Rattune`）的组件，不直接拼按钮、输入框、页签与芯片的样式链；新增控件先在该仓库补组件与组件测试，再用于 app。

## 项目阶段

当前阶段：**开发阶段**。未上线前不为旧版本保留兼容逻辑或兼容设计；切换阶段时同步修改本节。

## 项目事实

### 产品

- 产品名：文明战旗（Civilization）；对外名称与简称均为「文明战旗」。
- 产品描述：8 人联网酒馆战棋，把炉石酒馆战棋的对局骨架、文明系列的时代演进与科学史的人物和概念装进同一副牌。
- 产品形态：带服务端、带客户端。
- 用户规模：v0.1 面向小规模内测，房间制、8 人一局，服务端单实例；不做公开匹配与容量承诺，大规模用户量目标在 v0.2 上线时确定。
- 客户端平台：macOS 桌面端与 iOS 已实现（Godot 4 + GDScript）；Android 端在 v0.2。
- 视觉主题：客户端 UI 只有深色一套，不实现浅色主题与主题切换；UI 验证不做浅色检查。
- 客户端禁止使用 Godot 原生 tooltip（`tooltip_text`）：控件语义写入 `accessibility_name`，视觉解释由悬停详情层或页面内可见文案承担；禁止再新增 `tooltip_text` 赋值。
- 包名：`com.civilization.banner`（macOS bundle id），应用名 `Civilization`。
- 初始版本号：`v0.1`；版本记录在 `docs/versions/v0.1/`，已实现的产品与技术基线在 `docs/current/`。

### 仓库与入口

- 服务端：`server/`，Rust workspace（`protocol`、`protocol-gen`、`rule-engine`、`room-service`、`sim`、`bot-ai`、`ai-core`、`ai-model`、`ai-train`、`train-orchestrator`），房间服务入口 `server/crates/room-service/src/main.rs`，默认监听 `127.0.0.1:8080`。
- 客户端：`client/`，Godot 4.7.2 + GDScript，入口场景 `client/pages/login/login.tscn`。
- 客户端美术资源：`client/assets/{common,desktop,phone,pad}` 按平台分层，三端共用资源在 `common/`，页面背景按平台目录存放。导出预设据此分包：桌面包排除 `assets/phone/*` 与 `assets/pad/*`，移动包排除 `assets/desktop/*`；移动端仍是单包，包内带 phone 与 pad（pad 是 phone 未单独出图页面的框架图回退源），运行时按设备档位取图。
- 客户端引擎补丁版本固定 `4.7.2`（`make/client.mk` 的 `GODOT_VERSION`）；`make client-import` 与导出目标先校验本机引擎，版本不符直接失败。
- 规则引擎：`server/crates/rule-engine`，纯库，不依赖网络、数据库、时钟或文件 I/O；所有对局结算只在这里。
- 训练栈：单阶段训练在 `server/crates/ai-train`；Python 训练包在 `train/`（Python 3.13 + MLX 0.32.5，版本由 `train/uv.lock` 锁定），环境由 `make ai-python-setup` 装到 `output/ai-venv/`。`.ohmyrust` 与 Rust 构建都已迁出，`train/` 只保留 Python 训练包。线上推理只用纯 Rust 的 `server/crates/ai-model`，不依赖 Python/MLX。
- 卡牌数据：唯一数据源在 `docs/current/product/content/`，生成到 `server/data/current/`；其中 `client-content.json` 是客户端下发的展示内容（`GET /content`），`client-text.json` 是开发工具接口内嵌的内容文本（`scripts/gen_server_text.py` 生成），客户端包内不内置卡牌数据；生成物随源提交。
- 协议契约：唯一来源 `protocol/schema/v1/`；生成物 `protocol/generated/protocol.rs`、`protocol/generated/protocol.gd` 与 `client/generated/protocol.gd` 随源提交。
- 数据库迁移：`server/migrations/`，启动时由 `sqlx::migrate!` 执行。
- 纹理压缩工具：`tools/asset-compress/`，独立 Rust crate（不属于 `server/` workspace），把 `client/assets/**/*.png` 编码成 Godot 可识别的 BPTC/ASTC 产物与 `.import`/`.md5`；入口 `tools/asset-compress/src/main.rs`。
- 管理平台：`admin/`，独立 Rust workspace，crate 为 `admin-server`（卡牌/技能/卡面，训练路由转发给执行管理者）与 `admin-app`（Rune 客户端，macOS 与 iOS 全功能），构建产物在 `admin/target/`。训练编排（run 目录、阶段表、启动/停止/续跑、进程、报告、卡表指纹与训练任务执行管理）在 `server/crates/train-orchestrator`：常驻执行管理者 `train-orchestrator serve`（默认 `127.0.0.1:8791`，端点 `output/admin/supervisor.json`，日志 `output/logs/admin/supervisor.log`）独占训练 REST 接口并推进阶段到终态，`admin-server` 与命令行都是它的客户端，未运行时自动拉起，启动时自动恢复未完成 run；全部阶段支持阶段内续训。卡牌接口挂在 `/api/cards`、`/api/cards/{id}`、`/api/skills`、`/api/skills/{id}`，卡面走 `/api/cards/{id}/face`，与训练接口共用 Bearer 鉴权。admin-app 清单只声明 `rattune-app`，经 `rattune_app::run` 启动并由统一骨架接管窗口、令牌、安全区与错误界面，模块与记录二级页走 `RattuneRouter` 页面栈；Rune 固定 rev 随其统一，iOS 打包脚本 `admin/admin-app/ios/ios-app` 复制自 Rune（MIT）。
- 组件系统：独立仓库 `Rattune`（`/Users/gaoddy/Projects/Rattune`），组件库 `crates/rattune-ui`（令牌、容器、控件、状态）与应用栈 `crates/rattune-app`（骨架、导航、持久化、平台集成）。`admin-app` 以绝对路径引用 `crates/rattune-app`，组件库与 Rune 经其重导出，不复制组件与令牌。Rune rev 必须与 admin-app 一致；本机需同时 checkout Civilization 与 Rattune。应用栈与组件说明见该仓库 `docs/ai/technical/app-stack/app-stack.md` 与 `docs/ai/technical/component-library/rattune.md`。
- 部署：`deploy/helm/` 与 `server/Dockerfile`，入口为 `make deploy-*`；另有 `make deploy-dev` / `deploy-prod` 整包别名与 `deploy-<步骤>-<环境>` 单步别名。

### 命令与验证

- 顶层入口统一走根目录 `Makefile`，不手写等效命令。根 `Makefile` 只保留共享变量与验收入口，目标分册在 `make/`：`client.mk`（客户端构建、运行、检查、导出）、`content.mk`（内容、协议、资产、文档）、`server.mk`（服务端测试、模拟器、压测、联调）、`deploy.mk`（部署）、`release.mk`（客户端商店发布）、`deliver.mk`（任务 worktree 与合并队列）、`admin.mk`（管理平台构建、运行与 iOS 打包）。
- 全量检查：`make check`（协议生成物、文档数据、测试、静态检查、Rust 审计、确定性，外加训练 feature 的 `ai-test`/`ai-check`、`ai-python-check` 与 `admin-check`）；基础检查 `make check-core`（不含协议与 AI 专项检查）；客户端另有 `make client-check`、`make client-smoke`（`TESTS=<模块>`、`SMOKE=<场景>` 只跑单项，逗号分隔可多选）。
- 页面线框图：`make ui-wireframe PAGE=gallery`（`ALL=1` 出全部页面，`DEVICE=phone` 出手机档位），无头解算真实布局后写到 `output/wireframes/`（忽略目录）；`make ui-wireframe-all` 依次出 `desktop`/`tablet`/`phone` 三档全页面。日常改动不逐次重生成，只在合并到 `develop` 时由合并队列触发。
- 任务 worktree：`make worktree-create BRANCH=<完整分支名> [BASE=develop]`（委托 `worktree_create.sh`，前缀按 runbook 白名单，路径 `.worktrees/<分支名 / 换成 ->`；插件根取 `YONGCHUN_ROOT`，默认 `$HOME/Projects/YongChun`）、`make worktree-clean BRANCH=<完整分支名>`（分支已并入基线时移除 worktree 并删除任务分支）、`make worktree-list`、`make worktree-verify BRANCH=<完整分支名>`。
- 合并队列：配置在 `.yongchun/worktree-merge-queue.toml`，日常查看用 `make merge-queue-status`，正式合并走 `python3 <插件根>/skills/delivery/delivery-merge-queue/scripts/delivery_helper.py plan|run --config .yongchun/worktree-merge-queue.toml --branch <分支> --root <worktree 绝对路径>`。队列按改动路径选择模块验证：`protocol`、`server`、`train`、`admin`、`client`、`content`、`docs`、`root`；`train/` 改动跑 `make ai-python-check`，`admin/` 改动跑 `make admin-check`。
- 合并门禁：`server` 模块验证跑 `make server-test-if-changed`（按改动路径只跑受影响的 crate 与其依赖方；workspace 清单、卡牌数据等无法定位的改动跑全量，无服务端改动跳过；确定性测试随 `cargo test -p sim` 执行，不再单独跑 `sim-determinism`）、`make lint`、`make rust-audit`；AI crate 测试不参与合并。`client` 模块验证跑 `make -C .. client-check`，随后按 `make -C .. deliver-wireframes-if-view-changed` 判定：分支相对 `develop` 改了视图路径（`client/pages`、`client/ui`、`client/scenes`、`client/autoload`、字体、`project.godot`、线框探针、`scripts/ui_wireframe.py`）才生成线框并复制到 `output/wireframes-<分支名>/`；只有 `client/pages/<页面>/` 改动时只生成这些页面的三档，改到共享视图路径时生成全部页面，否则跳过；`FORCE=1` 强制全量。`content`、`docs` 模块与 `client-check` 内的数据校验走 `make data-check-if-changed`：按改动路径只跑内容文档、成就、纹理中对应的一组，无对应改动时跳过；改到生成或校验工具时跑全量，`FORCE=1` 强制全量。`root` 模块跑轻量 `make deliver-test`；手动全量门禁用 `make deliver-verify`。
- 运行态视图预览：`make ui-preview PAGE=game FIXTURE=game FOCUS=PlayersPanel`（`SCENE=` 任意场景、`SETUP=` 组件脚本、`DEVICE=phone` 手机档位），真实窗口直接查看；自检用 `make ui-preview-check ... EXPECT=SeatRow=8`。
- 纹理产物：`make asset-compress`（增量，源图未变按 source_md5 跳过）、`make asset-compress-check`（工具测试 + clippy + 60 张卡面 BC7 门禁）。
- 管理平台：`make admin-build` 构建服务端、客户端、执行管理者与 release 版 `ai-train`；`make admin-server-run` 启动本机服务（默认 `127.0.0.1:8790`）；`make supervisor-run` 前台启动执行管理者（默认 `127.0.0.1:8791`）；`make admin-app-run` 启动 macOS 客户端；`make admin-check` 跑格式、clippy 与单测；`make admin-ios-build` 只编译打包 iOS 产物，`make admin-ios-device ADMIN_IOS_DEVICE=<udid>` 构建、签名并安装到真机，`make build-admin-release-to-iphone` 自动选第一台已连接的 iPhone。接口与 iOS 步骤见 [管理平台](docs/current/technical/tools/admin-platform.md)。
- Rattune：独立仓库 `/Users/gaoddy/Projects/Rattune` 内 `make check` 跑格式、clippy 与单测。应用栈与组件说明见该仓库 `docs/ai/technical/app-stack/app-stack.md` 与 `docs/ai/technical/component-library/rattune.md`。
- 服务端测试与静态检查：`make test`、`make lint`、`make rust-audit`、`make deny`；全量对照用 `make test-no-ai`（排除 `ai-core`/`ai-model`/`ai-train`），合并门禁用增量入口 `make server-test-if-changed`。Rust 审计规则接受理由在 `server/.ohmyrust/project.json`，依赖例外见各自的 `deny.toml`；`server/clippy.toml`、`server/deny.toml` 与 `[workspace.lints]` 是分步启用的 lint 基线。细节见[技术现状](docs/current/technical/README.md)。
- AI 训练：环境 `make ai-python-setup` / `make ai-python-check`；全链由训练任务执行管理者推进：`make admin-build` 构建 `admin-server`/`admin-app`/`train-orchestrator`/`ai-train`，`make admin-server-run` 起本机服务，`make admin-app-run` 起客户端，启动、停止、续跑与报告在管理页完成；`make admin-check` 跑 `admin/` workspace 的格式、clippy 与测试。单阶段调试仍可 `make ai-board-pairs`、`make train-board-value`、`make ai-teacher-demos`、`make train-behavior-cloning`、`make train-recruit`、`make train-full-game`、`make ai-eval`；分析与检查 `make ai-sweep`、`make ai-curves`、`make ai-profile`、`make ai-bench`、`make ai-test`、`make ai-check`；深度分析报告用 `python3 scripts/ai_run_report.py <run 目录>` 生成 `report-deep.md`。管理页启动表单带「默认 / 快速诊断」参数预设，快速诊断用最小参数跑完整链；命令行启动用 `make train-orchestrator-run CONFIG=<参数 JSON>`（或 `train-orchestrator run` / `train-orchestrator resume --run-id <id>`，提交后立即返回，由执行管理者推进），与管理平台共用同一套编排；训练产物落在仓库根 `train-data/<卡表指纹>/`（已加入 `.gitignore`）：共享基座 `make base-build` 写 `base/`，分支 run 写 `<run>/`，评测缓存写 `eval-cache/`，fan-out 实验组写 `experiments/` 并用 `train-orchestrator experiment --config <组配置 JSON>` 提交；按阶段复用来源必须属于当前卡表指纹。训练参数、分片格式与产物落点见 [AI 机器人与训练](docs/current/technical/ai-bot-training.md)。
- 文档与数据：`make data-check`（全量）、`make data-check-if-changed`（按改动路径选分组）、`python3 scripts/validate_docs.py`。
- 端到端入口：
  - 服务端真实 WebSocket：`cargo test -p room-service --test e2e`（8 个机器人打完一局）；
  - 断线重连一致性：`cargo test -p room-service --test reconnect`；
  - 客户端到服务端：`make client-e2e`。
- 模拟器基线：`make sim-determinism`、`make sim-batch`、`make sim-report`。
- 并发容量压测：`make load-build` 后 `make loadtest`（稳态，默认 10 局/30s）、`make loadtest-ramp`（爬坡找上限）、`make loadtest-smoke`（2 局/5s 冒烟）；报告写 `output/loadtest-*.json`。
- 本地联调：`make dev-bots` 起服务端与 7 个机器人；客户端用 `make client-run`，桌面端产物用 `make client-export`，iOS 真机用 `make client-run PLATFORM=ios`（默认第一台已连接的 iPhone，`IOS_DEVICE_TYPE=ipad` 改选 iPad）。
- 快速别名：基础命令 `make run` 与 `make client-run` 不带环境，`ENV` 可选（默认 `local`）；设备别名 `run-<设备>-<环境>`（设备取 `desktop`/`iphone`/`ipad`/`phone`/`tablet`，环境取 `local`/`dev`/`prod`，如 `run-desktop-dev`）与真机别名 `run-ios-<设备>-<环境>`（如 `run-ios-ipad-dev`）都显式带环境；`run-iphone`/`run-ipad`/`run-desktop`/`run-phone`/`run-tablet`/`run-ios` 保留为对应 `local` 快捷入口。导出别名 `export-<平台>-<环境>` 同时固定平台与环境，`export-macos`/`export-local`/`export-steam`/`export-ios`/`export-android`/`export-aab` 转发到 `client-export`；`export-ipad-<环境>`（`local`/`dev`/`prod`）转发到 `PLATFORM=ios`，iOS 为 iPhone/iPad 通用包，产物同 `export-ios-<环境>`。`ENV`、`SERVER_URL`、`STEAM_APP_ID` 等参数照常透传。
- 客户端商店发布：`make release-setup` 安装并校验 fastlane；`make release-ios-testflight ENV=dev|prod` 构建 App Store 签名 IPA 并上传 TestFlight；`make release-android-internal ENV=dev|prod` 递增 versionCode、导出 AAB 并上传 Play internal；`make release-macos-notarize ENV=dev|prod` 导出 Steam 包、签名并由 fastlane 公证。凭证放 `~/.config/civilization/release-env.sh`，见 `docs/current/technical/client/release.md`。
- 数据库：`make db-up`、`make db-test`、`make db-reset`。
- 慢命令阈值：`120s`；预计超过该时长的命令放后台执行，读末尾输出与退出状态。

### 本地产物目录 output/

- `output/` 是纯缓存目录：任何内容都可随时整体删除，不保证下次还在。真源（素材源、发布记录、实验结论）一律不放这里。
- 固定路径只由 `make` 目标写入，不手改：`client/`（直接产物 `Civilization-<平台>-<构建号>.{app,zip,ipa,apk,aab}`、中间产物 `build/<平台>/<构建号>/`、戳记 `stamps/`）、`wireframes/`、`wireframes-<分支名>/`、`logs/<分支>/`、`loadtest-*.json`、`sim-batch.json`、`merge-queue/state.json`、`ai-curves/<分支>/`、`ai-profile/`、`ai-venv/`、`launchd/`（生成的 LaunchAgent plist）、管理平台的 `admin/`（token、endpoint.json、单实例锁、iOS 产物与独立 target）。
- 客户端构建号：桌面与 iOS 为 `<git 短号>[-dirty]-<环境>`；Android AAB 再加 `-aab`，发布时再加 `-vc<N>`；`make export-*` / `run-ios-*` 比对产物戳记，源码与配置未变时直接复用，不重复导出；`run-ios-*` 命中时连导入一并跳过，直接安装已有产物。
- 日志统一写 `output/logs/<当前分支>/`（分支名中的 `/` 换成 `-`；detached HEAD 用短提交号，取不到时回落 `local`）：`ui_smoke_<场景>.log`、`ui_preview.log`、`sim-report.log`、`loadtest-server.log`、`ai_profile.log`、`ai_bench.log`、训练日志 `<run_id>.log` 与 `admin/` 子目录，以及 `client-e2e/`、`dev-bots/` 子目录；切分支后日志互不覆盖。
- 一次性探针、截图与临时数据统一放 `output/scratch/<日期>-<主题>/`；任务结束前要么迁到真源位置，要么删除。
- 效果牌封面源按需临时放到 `output/effect-covers/generated/`（`ASSET_COVERS` 默认值），`make assets-covers` 处理完即可删除。
- `make font-subset` 自动把源字体下载到 `output/fonts/`，并在缺少 fontTools 时创建 `output/fonttools-venv/`；两者都是缓存，删掉后重跑目标即可恢复。
- 服务端发布记录写到 `docs/current/technical/deployment/releases/<日期>-<env>-<提交>.md`，不写进 `output/`。

### 文档

- `docs/` 骨架：`current/` 写已实现状态，`versions/<版本>/` 写版本规划、目标与进行中的记录，`docs/plan/` 放实施计划（本地忽略、不提交）；目录职责见 [docs/README.md](docs/README.md)。
- 版本入口：`docs/versions/v0.1/README.md`；验收记录：`docs/versions/v0.1/acceptance.md`。
- 跨版本路线：`docs/version-roadmap.md`。
