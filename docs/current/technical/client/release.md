# 客户端商店发布

> 状态：发布入口已实现；TestFlight 与 Play 首次上传依赖外部账号（App Store Connect 应用条目、Google Play 应用与服务账号）。
> 代码：`make/release.mk`、`fastlane/Fastfile`、`fastlane/Appfile`、`scripts/android_version_code.py`
> 验收：`make release-setup`、`make release-ios-testflight ENV=dev|prod`、`make release-android-internal ENV=dev|prod`、`make release-macos-notarize ENV=dev|prod`

本文记录三端商店发布入口、fastlane lane、凭证文件、版本号规则与失败排查；不描述客户端构建与导出预设本身（见[Godot 客户端](client.md)），也不描述产品需求（见[TestFlight 内测分发](../../../requirements/testflight-distribution.md)）。

## 1. 入口

| 命令 | 作用 |
| --- | --- |
| `make release-setup` | 检查 Ruby 版本（>= 3.2），安装或校验 bundler 2.7.2 与 `Gemfile` 依赖（fastlane 锁定 2.230.0），最后打印 fastlane 版本 |
| `make release-ios-testflight ENV=dev\|prod` | 检查凭证 → 校验构建环境 → `FORCE=1` 重导出 iOS Xcode 工程 → `fastlane ios testflight` 构建 App Store 签名 IPA 并上传 TestFlight |
| `make release-android-internal ENV=dev\|prod` | 检查凭证与 Android 导出前置 → `version/code` 递增 → 导出 AAB → `fastlane android internal` 上传 Google Play internal 轨道；上传成功后写回预设 |
| `make release-macos-notarize ENV=dev\|prod` | 检查凭证 → 导出 Steam 包 → `client-sign-steam` 签名 → `fastlane macos notarize` 提交公证并 staple |

- 三个发布目标都要求显式 `ENV=dev` 或 `ENV=prod`；不传或传其它值在配方开始前失败。`release-setup` 不受 `ENV` 门禁。
- iOS / Android：`ENV` 决定客户端连接地址的构建配置，规则与普通导出一致；`ENV=dev` 默认取 `build_config.gd` 的 `SERVER_URLS.dev`，可用 `CLIENT_DEV_SERVER_URL` 覆盖；`ENV=prod` 需要 `SERVER_URLS.prod` 或 `CLIENT_PROD_SERVER_URL`（可在 `release-env.sh` 或外部环境提供，source 后由嵌套的 `client-env-check` 校验）。
- macOS：`ENV` 只作为发布门禁，不影响构建配置；Steam 包的服务端地址由 `SERVER_URL` 提供，不调用 `client-env-check`。
- 凭证在 Godot 导出之前检查，缺变量时不会触发耗时导出。
- fastlane 负责 iOS 的 gym 构建/签名与 TestFlight 上传、Android 上传、macOS 公证；Godot 导出以及 Android/macOS 的签名仍由根 `make` 与现有脚本完成。

## 2. 凭证文件

发布凭证放在仓库外的 `~/.config/civilization/release-env.sh`。Makefile 以 `set -a` source 该文件，文件内只需普通赋值，变量会导出给 fastlane 子进程。可用 `RELEASE_ENV=<路径>` 覆盖默认位置。

现有 Android keystore 配置在 `~/Library/Application Support/Civilization/keystores/release.env`，当前只含 `ANDROID_KEYSTORE_*` 三项；导出 APK/AAB 时仓库根 `.env`（内容同上，已忽略提交）存在则由导出目标自动加载；可在新文件中先 source 它，再补 App Store Connect、Google Play 与 Steam 变量：

```sh
# ~/.config/civilization/release-env.sh
# Android keystore：复用现有配置
. "$HOME/Library/Application Support/Civilization/keystores/release.env"

# App Store Connect API Key：iOS TestFlight 与 macOS 公证共用
APP_STORE_CONNECT_API_KEY_ID="<Key ID>"
APP_STORE_CONNECT_API_ISSUER_ID="<Issuer ID>"
APP_STORE_CONNECT_API_KEY_PATH="$HOME/Library/Application Support/Civilization/keys/AuthKey_<Key ID>.p8"

# Google Play service account
GOOGLE_PLAY_JSON_KEY="$HOME/Library/Application Support/Civilization/keys/google-play.json"

# iOS / Android 发布构建的服务端地址（macOS Steam 包不用，改用 SERVER_URL）
# 留空时用 client/generated/build_config.gd 的 SERVER_URLS 表；这里写的值优先。
CLIENT_DEV_SERVER_URL="wss://<开发服务端地址>/ws"
CLIENT_PROD_SERVER_URL="wss://<发布服务端地址>/ws"

# macOS Steam 发布
SERVER_URL="wss://<发布服务端地址>/ws"
STEAM_APP_ID="<Steam App ID>"
CODESIGN_IDENTITY="Developer ID Application: <名称> (<TEAMID>)"
```

| 变量 | 使用入口 | 说明 |
| --- | --- | --- |
| `APP_STORE_CONNECT_API_KEY_ID` | iOS TestFlight、macOS 公证 | App Store Connect API Key 的 Key ID |
| `APP_STORE_CONNECT_API_ISSUER_ID` | iOS TestFlight、macOS 公证 | API Key 的 Issuer ID |
| `APP_STORE_CONNECT_API_KEY_PATH` | iOS TestFlight、macOS 公证 | `.p8` 文件路径；与 `APP_STORE_CONNECT_API_KEY_CONTENT` 二选一 |
| `APP_STORE_CONNECT_API_KEY_CONTENT` | iOS TestFlight、macOS 公证 | `.p8` 内容；未提供 `_PATH` 时使用 |
| `APP_STORE_CONNECT_API_KEY_CONTENT_BASE64` | iOS TestFlight、macOS 公证 | 设为 `true` 时把 `_CONTENT` 按 base64 解码 |
| `GOOGLE_PLAY_JSON_KEY` | Android | Google Play service account JSON 路径 |
| `ANDROID_KEYSTORE_PATH` | Android | release keystore 路径 |
| `ANDROID_KEYSTORE_USER` | Android | keystore alias |
| `ANDROID_KEYSTORE_PASSWORD` | Android | keystore 口令 |
| `CLIENT_DEV_SERVER_URL` | iOS、Android | `ENV=dev` 的构建服务端地址；可选，缺省用 `build_config.gd` 的 `SERVER_URLS.dev` |
| `CLIENT_PROD_SERVER_URL` | iOS、Android | `ENV=prod` 的构建服务端地址，与 `SERVER_URLS.prod` 二选一必填；macOS 不用，Steam 包改读 `SERVER_URL` |
| `SERVER_URL` | macOS | 写入 Steam 构建配置的服务端地址 |
| `STEAM_APP_ID` | macOS | Steam App ID，写入构建戳记 |
| `CODESIGN_IDENTITY` | macOS | Developer ID Application 签名身份 |

可选变量：

| 变量 | 默认 | 说明 |
| --- | --- | --- |
| `CIVILIZATION_IOS_BUILD_NUMBER` | 取 TestFlight 最新构建号 +1 | 指定 iOS build number，跳过自动取值 |
| `TESTFLIGHT_CHANGELOG` | 空 | TestFlight 构建说明 |
| `GOOGLE_PLAY_TRACK` | `internal` | Play 上传轨道 |
| `GOOGLE_PLAY_RELEASE_STATUS` | `draft` | Play 发布状态 |
| `NOTARIZE_PRINT_LOG` | 空 | 设为 `true` 时公证失败打印 Apple 返回的日志 |

- 凭证文件不要提交；建议权限设为 `600`。
- fastlane 的 `Appfile` 固定 bundle id / package name 为 `com.civilization.banner`，Apple 团队为 `Q62EFJPV3C`；这些值不在凭证文件中配置。

## 3. iOS TestFlight

1. 首次发布前运行 `make release-setup`。
2. `make release-ios-testflight ENV=dev` 或 `ENV=prod`。
3. 目标先 source 凭证并检查 ASC API Key；随后嵌套执行 `client-env-check`，确认环境地址可导出。
4. 以 `FORCE=1` 调用 `client-export-ios-project`：该目标只导出 Xcode 工程，不签名、不打包、不写戳记；默认会复用已存在的工程目录，但发布路径固定强制重导出，避免构建号不含内容指纹与 server URL 导致发出旧内容。
5. `fastlane ios testflight` 读取生成的工程：用 `latest_testflight_build_number` 取当前最新构建号并 +1，写入工程副本；设置 `CIVILIZATION_IOS_BUILD_NUMBER` 时直接使用该值。随后 `gym` 以 `Release`、`app-store` 导出方式构建 IPA（`-allowProvisioningUpdates`），再上传 TestFlight。
6. 上传默认不等待 Apple 处理（`skip_waiting_for_build_processing`）；命令返回时构建已提交，处理完成后才会出现在 TestFlight。

产物位置：工程 `output/client/build/ios/<构建号>/Civilization.xcodeproj`，IPA `output/client/build/ios/<构建号>/ipa/Civilization.ipa`。

本入口只做 TestFlight 内测分发，不做 App Store 正式提交与审核。

## 4. Android Google Play internal

1. 首次发布前运行 `make release-setup`；Android 另需 `client-export-android-check` 通过。
2. `make release-android-internal ENV=dev` 或 `ENV=prod`。
3. 目标先检查 `GOOGLE_PLAY_JSON_KEY` 文件与 `ANDROID_KEYSTORE_*`，再嵌套执行 `client-env-check`。
4. `python3 scripts/android_version_code.py next` 读取 `client/export_presets.cfg` 中所有 `version/code`，取最大值 +1；写回时 `commit --code` 只接受正整数（`^[1-9][0-9]*$`）。
5. 以该版本号导出 AAB，构建号依次追加 `-aab` 与 `-vc<N>`（如 `abc1234-dev-aab-vc3`）；产物 `output/client/Civilization-android-<构建号>.aab`。
6. `fastlane android internal` 上传到 Play 轨道，默认 `internal`、`draft`；可用 `GOOGLE_PLAY_TRACK` 与 `GOOGLE_PLAY_RELEASE_STATUS` 覆盖。
7. 上传成功后，脚本把所有 `version/code` 行写回 `client/export_presets.cfg`（原子写）；上传失败时保持原值。写回属于源文件改动，随发布提交。

## 5. macOS 公证

1. 钥匙串中准备 Developer ID Application 证书，凭证文件提供 `CODESIGN_IDENTITY`、`SERVER_URL`、`STEAM_APP_ID` 与 ASC API Key。
2. `make release-macos-notarize ENV=dev` 或 `ENV=prod`。
3. 目标检查上述变量后，嵌套导出 `PLATFORM=steam`；嵌套调用会清掉 `ENV`、`env` 与 `MAKEFLAGS`，因为 Steam 预设不接受 `ENV`，且外层 `ENV` 只作为发布门禁。
4. `client-sign-steam` 为嵌套 dylib 与 `.app` 签名（hardened runtime + `deploy/steam/entitlements.plist`），校验签名后打包 zip。
5. `fastlane macos notarize` 以 ASC API Key 调用 `notarytool submit --wait`，状态 `Accepted` 后默认 staple 到 `.app`；`NOTARIZE_PRINT_LOG=true` 可在失败时打印公证日志。

本入口不使用 `NOTARY_PROFILE`。

### 与 `make client-notarize` 的关系

`make client-notarize` 仍然可用，两个 macOS 入口互不替代、不共享状态：

| | `make release-macos-notarize` | `make client-notarize` |
| --- | --- | --- |
| 凭证 | App Store Connect API Key | `NOTARY_PROFILE`（`xcrun notarytool store-credentials`） |
| 产物 | 先导出 Steam 包，再调用 `client-sign-steam` | 复用已有 Steam 包与 `client-sign-steam` 的签名产物 |
| 公证 | fastlane 提交并 staple | `xcrun notarytool submit` + `stapler staple` + `stapler validate` + `spctl` 复核 |
| 依赖关系 | 自带导出步骤 | 需要先有 `make client-export PLATFORM=steam`；`client-notarize-check` 先于签名检查 `NOTARY_PROFILE` |

两者最终都作用于同一 Steam 产物路径；同一构建不要并发执行。`steam-upload` 只要求产物签名有效，任一入口完成签名后都可作为其前置。

## 6. 版本号规则

- iOS build number：默认取 TestFlight 最新构建号 +1，写到输出目录中的 Xcode 工程副本，不修改仓库内源文件；可用 `CIVILIZATION_IOS_BUILD_NUMBER` 指定。TestFlight 中不存在的应用条目无法取最新构建号。
- Android versionCode：`client/export_presets.cfg` 中所有 `version/code` 的最大值 +1；写回时 `commit --code` 只接受正整数。上传成功后写回全部 `version/code` 行并随发布提交；失败不写回。
- 构建号：桌面与 iOS 为 `<git 短号>[-dirty]-<环境>`；Android AAB 再追加 `-aab`，发布上传时再追加 `-vc<N>`（如 `abc1234-dev-aab-vc3`）。发布路径的构建号不包含工作区内容指纹与 server URL，因此 iOS 发布固定重导出工程。

## 7. 失败排查

| 现象 | 处理 |
| --- | --- |
| 提示缺少环境变量 | 检查 `~/.config/civilization/release-env.sh`；也可用 `RELEASE_ENV=<路径>` 指向其它文件。目标在导出前失败，不会留下半成品 |
| iOS 取最新 TestFlight 构建号失败 | App Store Connect 中先建立与 `com.civilization.banner` 对应的应用条目，并确认 API Key 有访问权限 |
| iOS 上传失败或签名失败 | 确认 Xcode 已登录团队、API Key 可自动更新配置文件；检查 `gym` 的 `export_method: app-store` 是否被当前 Xcode 接受（新版本可能改名为 `app-store-connect`），需要时同步修改 `fastlane/Fastfile` 与本文件 |
| Play 报 versionCode 已存在 | 上次 AAB 可能已上传但 `version/code` 未写回。用已上传的版本号执行 `python3 scripts/android_version_code.py commit --code <N>`，提交 `client/export_presets.cfg` 后再发布 |
| Play 上传权限或应用不存在 | 检查 service account 是否加入 Play Console 且拥有对应应用权限，包名是否为 `com.civilization.banner` |
| Android 导出失败 | 检查 `ANDROID_KEYSTORE_PATH` 文件、alias 与口令；确认 Godot 的 Android SDK / JDK 导出前置已配置 |
| macOS 公证被拒 | 设 `NOTARIZE_PRINT_LOG=true` 重跑查看 Apple 日志；确认使用 Developer ID Application 证书、hardened runtime 与 Steam 覆盖层库签名规则 |
| fastlane 或 bundler 不可用 | 重跑 `make release-setup`；Ruby 优先 `/opt/homebrew/opt/ruby/bin`；bundler 2.7.2 要求 Ruby >= 3.2，系统 Ruby 2.6 不满足 |

## 8. 关联文档

- [Godot 客户端](client.md)
- [客户端技术索引](../README.md)
- [TestFlight 内测分发需求](../../../requirements/testflight-distribution.md)
- [Apple 签名与公证需求](../../../requirements/apple-signing-notarization.md)
- [Google Play 发布配置需求](../../../requirements/google-play-release.md)
