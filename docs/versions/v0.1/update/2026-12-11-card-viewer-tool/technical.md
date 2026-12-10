# 卡牌查看工具技术方案

状态：已实现

## 1. 边界

- 新增开发工具 `tools/card-viewer`：Rune（Rust）原生应用，支持 macOS 与 iOS 真机。
- 工具只做「连接服务器 → 拉取 `GET /content` → 浏览卡牌」：列表、搜索、详情、单卡原始 JSON；卡面图经服务端读取。
- 服务端新增 `GET /cards/{id}/face`，从磁盘读取 `card_<id>_face.png` 并返回 PNG。
- 不改对局、协议、卡牌规则与客户端 Godot 工程；工具不进 `server/` workspace，不参与 `make check`。

## 2. 服务端

- 路由：`GET /cards/{id}/face`，与现有 `/content`、`/ws` 同级挂在根路径；本接口只服务开发工具，不引入 `/api/v1` 前缀，避免与既有契约不一致。该偏离写入本节备案。
- `id` 只允许 `[a-z0-9-]`，长度 1..=64；不合法或文件不存在返回 `404`，不区分两者。
- 卡面目录读取顺序：`CIVILIZATION_CARD_FACE_DIR` → `CARGO_MANIFEST_DIR/../../../client/assets/common/cards/faces` → `../client/assets/common/cards/faces`；取第一个存在的目录，全部不存在时所有请求 404。
- 配置在 `AppState` 装配时解析一次，字段 `card_face_dir: Option<Arc<PathBuf>>`，测试可替换为临时目录。
- 成功后返回 `image/png` 与 `Cache-Control: public, max-age=3600`；不读入内存后转码，直接 `tokio::fs::read` 返回字节。
- 部署环境（dev/prod）默认没有 `client/assets`；需要卡面时显式设置 `CIVILIZATION_CARD_FACE_DIR` 或同步资源目录，未配置时工具显示「无卡面」。
- 测试：路由单测覆盖成功、404（无图/非法 id）、`Content-Type`；目录解析用纯函数单测，不依赖进程环境变量。

## 3. 工具

- crate：`tools/card-viewer`，独立 Rust package（不属于 `server/` workspace），二进制名 `card-viewer`。
- Rune 依赖：`rune = { git = "https://github.com/anomalyco/rune", rev = "eb55b61a13473307437afbb0f68c5047da52c6ab" }`；`[patch.crates-io]` 同步 pin `winit`、`sctk-adwaita`、`parley_engine`、`wgpu-hal`、`naga` 到同一 rev。
- 其它依赖：`serde_json`（内容解析与原始 JSON）、`reqwest`（blocking + rustls-tls，HTTP/HTTPS 均可）、`image`（仅 png 解码）。
- 数据：启动后默认地址 `http://127.0.0.1:8080`；连接后 GET `{base}/content`，保存 `version`、`cards`、`skills` 原始 JSON。
- 界面：
  - 顶部：服务器地址输入框、连接按钮、状态行（版本、卡牌数、错误文本）。
  - 左侧：搜索框 + 虚拟列表（`virtual_rows`），行显示 id、类型、费用/攻击/生命；点击选中。
  - 右侧：卡面区（`GET {base}/cards/{id}/face`，404 显示「无卡面」）、字段表、技能列表（按 `skills` 解析同名 id）、单卡原始 JSON。
  - 搜索匹配 id、`card_type`、`era`、`subtype`，大小写不敏感。
- 网络与图片均在线程中执行，结果通过 `AppHandle::update` 回 UI；用序号丢弃过期的卡面/内容响应。
- macOS：普通窗口，默认 1100×760，可缩放。
- iOS：使用 Rune 的 `ios::view_app` 与 C 工厂；insets 读 `cx.safe_area()`；Info.plist 允许本地网络与 HTTP（`NSAllowsLocalNetworking`、`NSLocalNetworkUsageDescription`）。

## 4. 构建入口

- `make card-viewer-run`：`cargo run` 启动 macOS 版。
- `make card-viewer-check`：`cargo fmt --check`、`cargo clippy -- -D warnings`、`cargo test`。
- `make card-viewer-ios-device [DEVICE=<udid>]`：编译 `aarch64-apple-ios`，用 `tools/card-viewer/ios/ios-app` 打包、签名并安装到已连接真机；签名身份与描述文件从 `IOS_SIGN_IDENTITY` / `IOS_PROVISIONING_PROFILE` 读取，缺省用 Keychain 中匹配的描述文件。
- `make server-run`：`cd server && cargo run -p room-service`，与工具配合本地验证。
- iOS 打包脚本从 Rune 仓库 `scripts/ios-app` 复制到 `tools/card-viewer/ios/ios-app`（MIT，保留来源说明），避免运行时依赖 Rune 检出。

## 5. 文档

- 新增 `docs/current/technical/tools/card-viewer.md`：用途、启动、接口、服务端配置与 iOS 真机步骤。
- 更新 `docs/current/technical/README.md` 索引与 `AGENTS.md` 项目事实（工具目录与命令）。

## 6. 验证

- `make card-viewer-check`：格式、clippy、单测通过。
- `cargo test -p room-service`（或 `make test-no-ai`）：新增路由测试通过。
- `make server-run` + `make card-viewer-run`：macOS 连接本地服务，列表/搜索/详情/原始 JSON/卡面可见。
- iPhone 真机：安装后连接 Mac 局域网地址，完成同一组检查。
- 未配置卡面目录时：详情显示「无卡面」，其余功能正常。
