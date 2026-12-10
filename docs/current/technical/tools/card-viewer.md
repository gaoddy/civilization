# 卡牌查看工具

> 代码：`tools/card-viewer`、`make/tool.mk`
> 服务端接口：`server/crates/room-service/src/faces.rs`
> 验收：`make card-viewer-check`、`make card-viewer-run`、`make card-viewer-ios-device`

开发期查看服务端实际下发的卡牌内容：连接 `GET /content`，浏览卡牌列表、搜索、字段详情、技能定义与单卡原始 JSON，并按需显示卡面。

## 1. 启动

```sh
make server-run          # 本地服务端，默认 127.0.0.1:8080
make card-viewer-run     # macOS 版工具
```

工具默认地址 `http://127.0.0.1:8080`；输入其他地址时省略协议会按 `http://` 补全，末尾斜杠会被去掉。连接成功后在状态行显示内容版本与卡牌数，左侧自动选中第一张卡。

## 2. 界面

- 左侧：搜索框按 id、`card_type`、`era`、`subtype`、`taxon` 与分类值过滤；列表行显示 id、类型、时代、费用、攻击与生命。
- 右侧：卡面、字段表、技能列表（按 `skills` 引用解析 `content.skills`）与单卡原始 JSON。
- 无卡面、卡面请求失败或未配置卡面目录时显示「无卡面」，其他功能不受影响。

## 3. 服务端卡面接口

`GET /cards/{id}/face`：

- `id` 只接受小写字母、数字与连字符，长度 1–64；不合法、无卡面或未配置目录均返回 `404`。
- 成功返回 `image/png` 与 `Cache-Control: public, max-age=3600`。
- 目录按以下顺序取第一个存在的：`CIVILIZATION_CARD_FACE_DIR` → 构建机仓库内 `client/assets/common/cards/faces` → 从 `server/` 启动时的 `../client/assets/common/cards/faces`。
- dev/prod 部署默认没有 `client/assets`；需要卡面时显式设置 `CIVILIZATION_CARD_FACE_DIR` 或同步 `card_<id>_face.png` 到该目录。
- 卡面按 id 直接拼 `card_<id>_face.png`；`client-content.json` 中约有 432/668 张卡有卡面，其余返回 404。

## 4. iOS

依赖 Rust 的 `aarch64-apple-ios` 目标（`rustup target add aarch64-apple-ios`）。打包脚本 `tools/card-viewer/ios/ios-app` 复制自 Rune 仓库（MIT），不依赖本地 Rune 检出；Rune 依赖固定在 `tools/card-viewer/Cargo.toml`。

```sh
xcrun devicectl list devices
make card-viewer-ios-device CARD_VIEWER_IOS_DEVICE=<udid>
```

- 签名身份默认取 Keychain 中第一个 `Apple Development`；描述文件默认取 `~/Library/Developer/Xcode/UserData/Provisioning Profiles` 下最新的一个。可用 `CARD_VIEWER_IOS_SIGN`、`CARD_VIEWER_IOS_PROFILE` 覆盖。
- 脚本从描述文件读取 TeamIdentifier，生成 `application-identifier`、`com.apple.developer.team-identifier` 与 `get-task-allow` 三项 entitlement。
- `ios/Info.plist` 允许 HTTP 与本地网络（`NSAllowsArbitraryLoads`、`NSAllowsLocalNetworking`），仅用于开发工具；真机连接 Mac 时填写 Mac 的局域网地址，例如 `192.168.1.10:8080`。
- 首次连接局域网地址时系统会弹出本地网络权限，需要允许。

## 5. 限制

- 工具只读，不修改服务端或卡牌数据。
- 卡面请求为整张 PNG，未做缩略图；弱网与大量切换时等待时间取决于单张大小（约 0.5 MB）。
- 工具不参与 `make check`，依赖 Rune 固定 rev，首次构建需要拉取 Rune 仓库并编译 wgpu。
