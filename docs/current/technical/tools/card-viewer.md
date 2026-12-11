# 卡牌查看工具

> 代码：`tools/card-viewer`、`make/tool.mk`；组件见独立仓库 Rattune
> 服务端接口：`server/crates/room-service/src/dev_api.rs`、`faces.rs`
> 验收：`make card-viewer-check`、`make card-viewer-run`、`make card-viewer-ios-device`

开发期查看服务端卡牌与技能：卡牌索引支持服务端筛选，详情包含中文名、英雄介绍、技能文本与完整规则数据；技能有独立索引与详情；卡面按需读取。

## 1. 启动

```sh
make server-run          # 本地服务端，默认 127.0.0.1:8080
make card-viewer-run     # macOS 版工具
```

默认地址随构建类型：debug（`cargo run`）为 `http://127.0.0.1:8080`，release（iOS 安装包等）为 `https://civilization.satori.host`。地址可随时在界面里修改；省略协议按 `http://` 补全，末尾斜杠会去掉。连接成功后在状态行显示内容版本、当前卡牌命中数与技能总数。

## 2. 界面

交互以手机为主；窗口宽度 ≥760pt 时使用桌面布局，其余按手机布局处理。

### 桌面

- 紧凑控制台布局：列表为单行多列（名称 / id / 费·攻血），详情顶部是卡面缩略图、名称与数值徽章，内容按「概览 / 技能（技能页为效果）/ JSON」分页签。
- 服务器地址与「连接」按钮在顶部工具条；键盘 `↑`/`↓` 在列表内移动选中项，文本输入框获得焦点时方向键仍用于编辑。

### 手机

- 顶部只有 44pt 搜索框、44pt 横向筛选条与 `⋯` 设置；服务器地址、连接、外观、版本与错误状态收在底部设置层，地址仍可修改。
- 底部 56pt「卡牌 / 技能」页签，可点区 44pt；状态行只显示加载、错误或卡牌/技能数量。
- 列表行 64pt：名称、时代 · 等级 · 类型、费用 · 攻血与 `›`。
- 点行进入全屏详情：卡面全宽，下面是名称、数值徽章与「概览 / 技能（技能页为效果）/ JSON」页签。顶部 `‹` 返回；从左缘右滑同样返回。
- 详情页内滑到底部继续滚动；搜索框聚焦时底部内容随键盘上移。
- 加载、空态、错误与未连接都在列表位置给出提示；未连接时提示从右上角设置服务器。

### 外观

- 三档「系统 / 浅色 / 深色」：桌面在页签行右侧，手机在设置层；切换即时重建界面，并同步原生窗口外观。
- 默认跟随系统，系统外观变化时界面自动跟随；选择不持久化，重启回到跟随系统。

### 交互实现

- 列表点按：`El::on_press`。
- 全屏详情推入/退出：详情页常驻，`El::offset` + `tok::motion::SNAPPY` 滑动。
- 左缘右滑返回：`El::on_edge_drag(SwipeEdge::Left, 44.0)`，`Drag::dx` 实时改位移，松手按 32% 宽度或速度阈值决定关闭，`Drag::cancelled()` 复位。
- 设置层与键盘：`El::modal`、`El::on_background_press`、`El::on_escape`；`Cx::keyboard_inset()` 处理底部回避。
- 可访问性：页签用 `role("tab")` + `a11y_selected`，按钮补齐 `label`。
- 控件统一走独立仓库 Rattune（`/Users/gaoddy/Projects/Rattune`）的组件（按钮、图标按钮、输入框、页签、芯片、列表行、徽章）；居中、触控尺寸与无障碍语义由 Rattune 负责，`view.rs` 不再直接拼这些控件的样式链。

### 数据行为

- 「卡牌」页签：搜索框按 id 或中文名过滤；筛选按钮支持类型（全部/随从/效果）、科学家（全部/是/否）、商店池（全部/是/否）。
- 「技能」页签：搜索框按 id、中文名或技能文本过滤；列表行显示中文名、关键词与费用。
- 搜索与筛选都通过接口参数发给服务端，不在本地过滤；输入变化即重新请求。

## 3. 服务端接口

四个接口与 `/content`、`/ws` 同级挂在根路径。

| 接口 | 说明 |
| --- | --- |
| `GET /cards` | 卡牌索引，返回摘要列表 |
| `GET /cards/{id}` | 卡牌详情，含 `name`、`introduction`（英雄卡）、`display_cost` 与完整 `skills` |
| `GET /skills` | 技能索引，返回摘要列表 |
| `GET /skills/{id}` | 技能详情，含 `name`、`text`、`text_golden` 与引用卡牌 |

- 索引不分页，返回全部命中项；未知 id 返回 `404` 与 `{"error":"not_found"}`。
- 响应带 `version`（内容版本）与 `locale`；`Cache-Control: no-cache`。
- 卡牌筛选参数：`q`（id/中文名）、`card_type`、`era`、`subtype`、`taxon`、`level`、`scientist`、`in_shop_pool`、`play`。
- 技能筛选参数：`q`（id/中文名/文本）、`keyword`、`cost`。
- `locale` 缺省或该语言没有内容文本时回落 `zh-Hans`；当前 `en` 只有界面文案。

### 卡面

`GET /cards/{id}/face`：

- `id` 只接受小写字母、数字与连字符，长度 1–64；不合法、无卡面或未配置目录均返回 `404`。
- 成功返回 `image/png` 与 `Cache-Control: public, max-age=3600`。
- 目录按以下顺序取第一个存在的：`CIVILIZATION_CARD_FACE_DIR` → 构建机仓库内 `client/assets/common/cards/faces` → 从 `server/` 启动时的 `../client/assets/common/cards/faces`。
- dev/prod 部署默认没有 `client/assets`；需要卡面时显式设置 `CIVILIZATION_CARD_FACE_DIR` 或同步 `card_<id>_face.png` 到该目录。
- 卡面按 id 直接拼 `card_<id>_face.png`；`client-content.json` 中约有 432/668 张卡有卡面，其余返回 404。

### 文本生成

`scripts/gen_server_text.py` 从 `client/text/<locale>.csv` 提取内容 key，生成 `server/data/current/client-text.json`（随源提交，服务端内嵌）。`make data` 在 `gen_text.py` 之后执行；`make data-check` 校验漂移。

## 4. iOS

依赖 Rust 的 `aarch64-apple-ios` 目标（`rustup target add aarch64-apple-ios`）。打包脚本 `tools/card-viewer/ios/ios-app` 复制自 Rune 仓库（MIT），不依赖本地 Rune 检出；Rune 依赖固定在 `tools/card-viewer/Cargo.toml`。

```sh
make build-card-viewer-release-to-iphone              # 自动选第一台已连接的 iPhone
make card-viewer-ios-device CARD_VIEWER_IOS_DEVICE=<udid>  # 指定设备
```

- `build-card-viewer-release-to-iphone` 用 `scripts/ios_device.py` 自动选第一台可用的 iPhone，再走下面同一套构建、签名与安装流程；`CARD_VIEWER_IOS_DEVICE` 有值时直接使用该设备，不再自动选择。
- 签名身份默认取 Keychain 中第一个 `Apple Development`；描述文件默认取 `~/Library/Developer/Xcode/UserData/Provisioning Profiles` 下最新的一个。可用 `CARD_VIEWER_IOS_SIGN`、`CARD_VIEWER_IOS_PROFILE` 覆盖。
- 脚本从描述文件读取 TeamIdentifier，生成 `application-identifier`、`com.apple.developer.team-identifier` 与 `get-task-allow` 三项 entitlement。
- 内置 `client/assets/common/fonts/NotoSansSC-Regular-subset.ttf`，启动时注册为 Han 脚本回退；iOS 系统字体回退覆盖不全，不能依赖系统字体显示中文。
- iOS 安装包为 release 构建，默认连接 `https://civilization.satori.host`；调试本地服务端时在地址栏改成 Mac 的局域网地址。
- `ios/Info.plist` 允许 HTTP 与本地网络（`NSAllowsArbitraryLoads`、`NSAllowsLocalNetworking`），仅用于开发工具；真机连接 Mac 时填写 Mac 的局域网地址，例如 `192.168.1.10:8080`。
- 首次连接局域网地址时系统会弹出本地网络权限，需要允许。

## 5. 限制

- 工具只读，不修改服务端或卡牌数据。
- 索引一次返回全部命中项，没有分页；当前数据量约 668 张卡、600 个技能。
- 卡面请求为整张 PNG，未做缩略图；弱网与大量切换时等待时间取决于单张大小（约 0.5 MB）。
- 工具不参与 `make check`；card-viewer 用 `make card-viewer-check` 校验，组件库在独立仓库 Rattune 内用 `make check` 校验。两者依赖同一 Rune 固定 rev，首次构建需要拉取 Rune 仓库并编译 wgpu；本机需同时 checkout Civilization 与 Rattune。
