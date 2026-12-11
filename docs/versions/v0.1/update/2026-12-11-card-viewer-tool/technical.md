# 卡牌查看工具技术方案

状态：已实现

> 路径说明：本工具的客户端、iOS 打包与卡牌接口已在[文明战旗管理平台](../../../v0.2/update/2026-12-11-admin-platform/technical.md)中并入 `admin/`；`tools/card-viewer` 与 `room-service` 的卡牌开发接口已退役。

## 1. 边界

- 新增开发工具 `tools/card-viewer`：Rune（Rust）原生应用，支持 macOS 与 iOS 真机。
- 工具改为调用服务端卡牌/技能接口，不再自行拉取 `/content` 后本地过滤。
- 服务端新增四个开发工具接口：卡牌索引、卡牌详情、技能索引、技能详情；卡面仍走 `GET /cards/{id}/face`。
- `GET /content`、`/ws`、对局协议、卡牌规则与 Godot 客户端不变。
- 工具不进 `server/` workspace，不参与 `make check`。

## 2. 服务端

### 2.1 接口

四个接口挂在根路径，与 `/content`、`/ws` 同级；本接口只服务开发工具，不引入 `/api/v1` 前缀。该偏离备案。

| 接口 | 说明 |
| --- | --- |
| `GET /cards` | 卡牌索引，返回摘要列表，支持筛选 |
| `GET /cards/{id}` | 卡牌详情，含翻译文本与完整技能 |
| `GET /skills` | 技能索引，返回摘要列表，支持筛选 |
| `GET /skills/{id}` | 技能详情，含翻译文本与引用它的卡牌 |

- 索引不分页，返回全部命中项；数据量约 668 张卡、600 个技能。
- 所有响应带 `version`（沿用 `/content` 的内容版本）与 `locale`。
- 未知 id 返回 `404` 与 `{"error":"not_found"}`；参数不合法按不命中处理，不返回 400。
- 成功响应 `Content-Type: application/json; charset=utf-8`，`Cache-Control: no-cache`。

### 2.2 筛选参数

卡牌索引：

- `q`：匹配 id 或中文名，大小写不敏感。
- `card_type`、`era`、`subtype`、`taxon`、`level`：精确匹配。
- `scientist`、`in_shop_pool`：`true`/`false`（也接受 `1`/`0`）。
- `play`：命中 `categories` 中 `kind=play` 的取值。

技能索引：

- `q`：匹配 id、中文名或技能文本，大小写不敏感。
- `keyword`、`cost`：精确匹配。

### 2.3 响应结构

卡牌索引项：`id`、`name`、`card_type`、`era`、`level`、`display_cost`、`attack`、`health`、`scientist`、`in_shop_pool`、`subtype`、`taxon`、`play`（分类值数组）。

卡牌详情：

```json
{"version":"…","locale":"zh-Hans",
 "card":{"…规则卡全部字段…","name":"…","display_cost":3,"introduction":"…（英雄卡才有）"},
 "skills":[{"…技能规则字段…","name":"…","text":"…","text_golden":"…（与普通文本不同时才有）"}]}
```

技能索引项：`id`、`name`、`keyword`、`cost`、`uses_per_turn`。

技能详情：`skill` 为技能规则字段加 `name`、`text`、`text_golden`；`cards` 为引用该技能的卡牌 `{id,name}` 列表。

### 2.4 文本

- 展示文本来自 `client/text/<locale>.csv` 的内容 key：`card.<id>.name`、`card.<id>.introduction`、`skill.<id>.name`、`skill.<id>.text`、`skill.<id>.text.golden`。
- 新增 `scripts/gen_server_text.py`，从文本表提取内容 key，生成 `server/data/current/client-text.json`（随源提交），由服务端 `include_str!` 内嵌。
- 生成物结构：`{"default_locale":"zh-Hans","locales":{"zh-Hans":{…}}}`；`make data` 在 `gen_text.py` 之后执行，`data-check` 增加 `--check`。
- `locale` 参数缺省或没有内容 key 时回落 `default_locale`；当前只有 `zh-Hans` 有内容文本，`en` 只含界面文案。
- 文本缺失时名称回落 id，技能文本为空串。

### 2.5 实现

- 新增 `server/crates/room-service/src/dev_api.rs`，路由在 `net.rs` 注册。
- 数据从已内嵌的 `cards.json`、`skills.json` 与生成的 `client-text.json` 解析一次（`OnceLock`），建立 id 索引；不修改 `rule-engine` 类型，也不新增数据库。
- 卡面接口 `faces.rs` 不变。

## 3. 工具

- crate：`tools/card-viewer`，独立 Rust package（不属于 `server/` workspace），二进制名 `card-viewer`。
- Rune 依赖：`rune = { git = "https://github.com/anomalyco/rune", rev = "eb55b61a13473307437afbb0f68c5047da52c6ab" }`；`[patch.crates-io]` 同步 pin `winit`、`sctk-adwaita`、`parley_engine`、`wgpu-hal`、`naga` 到同一 rev。
- 其它依赖：`serde_json`、`reqwest`（blocking + rustls-tls + json）、`image`（仅 png 解码）。
- 界面：
  - 顶部：服务器地址、连接按钮、状态行（内容版本、卡牌数、技能数、错误）。
  - 两个页签：「卡牌」「技能」。
  - 卡牌页：搜索框 + 筛选按钮（类型：全部/随从/效果；科学家：全部/是/否；商店池：全部/是/否）+ 虚拟列表；行显示中文名与 id。
  - 卡牌详情：卡面、中文名、id、字段表、英雄介绍、技能（名称 + 文本）、原始 JSON。
  - 技能页：搜索框 + 列表；行显示中文名、关键词与 id。
  - 技能详情：中文名、文本（含金色文本）、效果 JSON、引用该技能的卡牌（可点击跳到卡牌详情）。
- 搜索与筛选通过索引接口参数发给服务端，不在本地过滤；输入变化时重新请求，序号丢弃过期响应。
- 详情与卡面各自请求；卡面 404 显示「无卡面」。
- macOS：窗口默认 1100×760；iOS：`ios::view_app` + `C` 工厂，读 `cx.safe_area()`，Info.plist 允许本地网络与 HTTP。

## 4. 构建入口

- `make card-viewer-run`：`cargo run` 启动 macOS 版。
- `make card-viewer-check`：`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`。
- `make card-viewer-ios-device CARD_VIEWER_IOS_DEVICE=<udid>`：编译 `aarch64-apple-ios`，用 `tools/card-viewer/ios/ios-app` 打包、签名并安装；签名身份与描述文件可用 `CARD_VIEWER_IOS_SIGN` / `CARD_VIEWER_IOS_PROFILE` 覆盖。
- `make server-run`：只起服务端，供工具联调。
- iOS 打包脚本从 Rune `scripts/ios-app` 复制（MIT），避免运行时依赖 Rune 检出。

## 5. 文档

- `docs/current/technical/tools/card-viewer.md`：接口、筛选参数、启动与 iOS 步骤。
- `docs/current/technical/README.md` 与 `AGENTS.md` 同步工具说明。

## 6. 验证

- `make card-viewer-check`：格式、clippy、单测通过。
- `cargo test -p room-service dev_api`：四个接口的筛选、详情、404 与文本回落。
- `python3 scripts/gen_server_text.py --check`：文本生成物无漂移。
- `make server-run` + `make card-viewer-run`：卡牌索引/筛选/详情、技能索引/详情、卡面与原始 JSON 可见。
- iPhone 真机：安装后连接 Mac 局域网地址完成同一组检查。
- 未配置卡面目录时：详情显示「无卡面」，其余功能正常。
