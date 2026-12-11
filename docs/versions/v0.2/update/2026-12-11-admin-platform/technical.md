# 文明战旗管理平台技术方案

状态：已实现

关联：[AI 训练管理与对局报告增强](2026-12-11-ai-train-dashboard/technical.md)、[卡牌查看工具](../../../v0.1/update/2026-12-11-card-viewer-tool/technical.md)

## 1. 边界

- 将 `train/hub-server`、`train/hub-app` 升级为「文明战旗管理平台」，迁到顶层 `admin/` 独立 Rust workspace，crate 为 `admin-server` 与 `admin-app`；`train/` 只保留 Python 训练包。
- 将 `room-service` 的卡牌/技能/卡面开发接口迁入 `admin-server`，挂在 `/api` 命名空间；迁入后删除 `room-service` 的 `/cards`、`/skills`、`/cards/{id}/face` 与 `dev_api`、`faces` 实现。
- 退役 `tools/card-viewer`：界面、iOS 打包脚本与状态迁入 `admin-app`，独立应用与 `make/tool.mk` 一并删除。
- 管理平台支持 macOS 与 iOS；iOS 与 macOS 功能一致。使用范围为本人设备：默认监听回环，真机连接时允许非回环监听并必须带 token。
- 不改训练算法、阶段表、验收门槛、卡牌数据与规则引擎；不改 Godot 客户端与对局协议。

## 2. 目录与构建

```text
admin/
  Cargo.toml            # 独立 Rust workspace
  admin-server/         # axum；训练编排 + /api 卡牌接口
  admin-app/            # Rune 客户端；训练/卡牌/设置三模块
    ios/ios-app         # Rune iOS 打包脚本（MIT）
```

- `admin/target/` 为构建产物，已加入 `.gitignore`；`train/Cargo.toml`、`train/Cargo.lock` 与 `train/.ohmyrust` 随 crate 迁出删除或迁移。
- 构建入口 `make/admin.mk`：`admin-build`、`admin-server-run`、`admin-app-run`、`admin-check`、`admin-ios-build`、`admin-ios-device`、`build-admin-release-to-iphone`。
- 根 `Makefile` 的 `check` 用 `admin-check` 代替 `train-hub-check`；`rust-audit` 的第三个 workspace 从 `train` 改为 `admin`；合并队列新增 `admin` 模块（`make admin-check`），`train` 模块改跑 `make ai-python-check`。

## 3. 服务端

- 保留原有训练接口与行为，路径、令牌、单实例锁与自动拉起逻辑不变；状态目录从 `output/train-hub/` 改为 `output/admin/`，二进制为 `admin/target/release/admin-server`。
- 新增 `/api/cards`、`/api/cards/{id}`、`/api/cards/{id}/face`、`/api/skills`、`/api/skills/{id}`，全部经过现有 Bearer 中间件。
- 卡牌数据继续内嵌 `server/data/current/` 的 `cards.json`、`skills.json`、`client-text.json`；内容版本取 `client-content.json` 的 `version`。
- 卡面目录由 `CIVILIZATION_CARD_FACE_DIR` 或 `repo_root/client/assets/common/cards/faces` 解析，装配时写入 `Hub`；无目录或卡面返回 `404`。
- 原 `dev_api` 的筛选、详情、本地化与 404 测试迁入 `admin-server`，另补无 token `401` 用例。

## 4. 客户端

- 状态合并为一个 `State`：训练字段保留原语义；卡牌字段加 `cards_`/`card_`/`skill_` 前缀，避免与训练状态冲突；卡牌请求使用训练模块的 `base()` 与 `effective_token()`。
- 一级模块 `Module::{Train, Cards, Settings}`；macOS 侧边栏 + 工作区，iOS/窄窗口顶部一级页签。训练内部页签为「训练/详情/报告」，卡牌内部页签为「卡牌/技能」。
- 视图拆分为 `view/mod.rs`（外壳）、`view/train.rs`、`view/cards.rs`、`view/settings.rs`；卡牌视图沿用原桌面控制台与手机下钻/滑动返回实现，去掉自带的地址栏、连接按钮与设置层。
- 外观 `Appearance::{System, Light, Dark}` 放入共享状态；默认跟随系统，切换调用 `set_color_scheme`，不持久化。应用名「文明战旗管理平台」，app id `com.civilization.admin`。
- iOS 版包含训练与卡牌全部模块；`admin-app` 增加 `staticlib` 与 `admin_app_create_view` C 工厂。

## 5. 验证

- `make admin-check`：格式、clippy 与全部单测（含卡牌接口 401/200、筛选/详情/404、外壳与卡牌渲染、外观切换）。
- `make admin-build`：`admin-server` 与 `admin-app` release 构建。
- `make admin-ios-build`：`aarch64-apple-ios` 编译并产出 `output/admin/ios/AdminApp.app`。
- `cd server && cargo test -p room-service`：删除旧接口后房间服务测试通过。
- `make deliver-test`：合并队列配置与目标引用一致。
- `python3 scripts/validate_docs.py`：文档链接与数据校验通过。

## 6. 未覆盖

- iOS 真机安装依赖本机签名身份、描述文件与已连接设备；缺任一时只验证编译产物，安装步骤记为未验证。
- 非回环监听的 token 由用户显式提供；本方案不增加 TLS、账号或多用户权限。
