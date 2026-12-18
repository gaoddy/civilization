# 登录

> 状态：已实现
> 场景：`client/pages/login/login.tscn`
> 脚本：`client/pages/login/login.gd`；表单区块 `login_panel.gd`（`LoginPanel`）
> 验证：`make client-smoke SMOKE=login_steam`（`client/tests/ui_smoke_login_steam.tscn`）

## 1. 目的、入口与返回

- 目的：按构建渠道完成身份认证。开发渠道（非 Steam）使用手机号 + 密码登录，并提供手机号 + 密码注册（注册成功直接登录）；Steam 渠道自动取票登录；两种渠道共用同一套连接与认证消息。
- 入口：应用启动主场景；运行中会话失效或需要重新登录时导航回本页。
- 登录过：非 Steam 渠道认证或注册成功后在本机保存服务端下发的续登令牌；下次启动直接用该令牌续登，不显示登录界面，成功进入大厅、房间或对局；令牌失效（过期或被顶号）时清除本机令牌并回落到登录表单。Steam 渠道仍按 Steam 票据自动登录。
- 出口：
  - 认证成功且已有对局视图或选英雄状态，进入对局页。
  - 认证成功且已在房间中，进入房间等待页。
  - 其余认证成功进入大厅。
- 本页不展示段位、房间或对局信息，只承载认证流程与状态提示。

## 2. 结构层级

```text
软件背景 PageBackground（bg_login.png，整窗 cover）
└─ 页面容器 PageBody → PageSurface（结构框架 bg_login_surface.png，设计画布尺寸）
   └─ CenterContainer（全屏）
      └─ LoginPanel（宽 440，纵向间距 space-md-plus）
         ├─ 标题「文明：七时代演进」
         ├─ 开发渠道
         │  ├─ 说明文案
         │  ├─ LoginModeTabs：LoginModeButton「登录」 / RegisterModeButton「注册」
         │  ├─ 分隔线
         │  ├─ 手机号（FormField，登录与注册共用，切换模式保留已输入内容）
         │  ├─ 密码（PasswordField，掩码输入 + 显示/隐藏切换，两种模式都显示）
         │  ├─ RegisterFields（注册模式显示，默认隐藏）
         │  │  ├─ 确认密码（PasswordField，掩码输入 + 显示/隐藏切换）
         │  │  ├─ 显示名（FormField，预填「玩家A」）
         │  │  └─ 密码规则提示
         │  ├─ LoginButton「登录」/「注册并登录」
         │  └─ StatusLabel：本地校验、认证与连接状态
         └─ Steam 渠道
            ├─ 说明文案
            ├─ 分隔线
            ├─ StatusLabel：自动登录与失败原因
            ├─ SteamNamePrompt（默认隐藏）
            │  ├─ SteamNameField（最长 20 字符）
            │  ├─ 名字规则提示
            │  └─ SteamNameSubmitButton「确定」
            ├─ RetryButton「重试」（默认隐藏）
            └─ ExitButton「退出」
```

- 渠道由构建决定，两种表单互斥构建；开发渠道没有 Steam 重试与退出按钮，Steam 渠道没有手机号与密码输入框。
- `LoginPanel` 只构建展示区块并发出 `login_pressed`、`retry_pressed`、`exit_pressed`、`name_submit_pressed`、`mode_changed`；连接、认证、顶号与导航仍由 `login.gd` 负责。
- 节点名固定为 `LoginButton`、`StatusLabel`、`LoginModeButton`、`RegisterModeButton`、`RegisterFields`、`RetryButton`、`ExitButton`、`SteamNamePrompt`、`SteamNameField`、`SteamNameSubmitButton`。
- 登录模式与注册模式共用手机号与主密码输入框；切换模式只切换确认密码与展示名区块、主按钮文案，并清空状态提示、保留手机号。注册模式下可见密码与确认密码两个输入框。
- 两个密码输入框默认掩码显示，各自带「显示 / 隐藏」按钮；点击只切换明文可见性与按钮文案，不改输入内容。

## 3. 状态清单

| 状态 | 触发 | 表现 | 出口 |
| --- | --- | --- | --- |
| 开发渠道初始 | 非 Steam 构建进入页面且没有本机令牌 | 默认登录模式：手机号、密码与「登录」按钮，注册区块隐藏 | 切到注册或点「登录」提交 |
| 切换注册模式 | 点 `RegisterModeButton` 或 `LoginModeButton` | 注册模式显示密码、确认密码与展示名，主按钮文案在「登录」「注册并登录」间切换，状态提示清空，手机号保留 | 提交注册；可随时切回登录 |
| 查看密码 | 点密码或确认密码输入框的「显示」按钮 | 对应输入框明文显示，按钮文案变为「隐藏」；再次点击恢复掩码 | 继续输入或提交 |
| 本地校验失败 | 提交时手机号非法、密码不合规、确认密码不一致或展示名非 2–20 字符 | 停留在当前模式，`StatusLabel` 显示对应原因，不发起连接，输入保留 | 修正后再次提交 |
| 连接中 | 校验通过且连接未建立 | 提交与模式切换按钮禁用，`StatusLabel` 显示「正在连接」与目标地址 | 连接建立后自动发送登录或注册消息 |
| 认证中 | 连接建立、登录或注册消息已发 | `StatusLabel` 显示「正在认证」 | 认证结果到达后导航 |
| 登录失败 | 服务端返回 `AUTH_FAILED` | `StatusLabel` 显示服务端凭据错误文案「手机号或密码错误」并恢复提交，输入保留 | 修改后重试 |
| 注册失败 | 手机号已注册、展示名被占用或长度非法、密码不合规、手机号非法 | `StatusLabel` 显示对应错误文案（`PHONE_TAKEN`、`DISPLAY_NAME_TAKEN`、`DISPLAY_NAME_INVALID`、`PASSWORD_INVALID`、`PHONE_INVALID` 等）并恢复提交，输入保留 | 修改后重试 |
| 本机令牌续登 | 非 Steam 构建启动且本机有续登令牌 | 不构建登录表单，只保留页面背景；连接后发送 `AuthRequest{token}` | 成功后进入大厅/房间/对局；失败清除令牌并显示登录表单 |
| 令牌失效回落 | 续登返回 `TOKEN_EXPIRED` 等错误，或续登前断线 | 显示登录表单，状态行显示错误原因，登录按钮可用 | 玩家重新登录；断线保留本机令牌供下次启动重试 |
| 本地调试自动登录 | `LocalServer.enabled` 且 `auto_flow` | 本地服务就绪后自动提交预填的开发凭据；返回 `AUTH_FAILED` 时自动切到注册再提交一次 | 成功进入大厅/房间/对局，失败停留本页 |
| 开发渠道断线 | 连接关闭且未被顶号 | `StatusLabel` 显示「连接已断开」，提交与模式切换恢复可用 | 玩家再次提交 |
| Steam 自动登录 | Steam 构建进入页面 | 启动检查 → 取票 → 连接 → 认证，`StatusLabel` 依次更新 | 成功后导航；失败显示原因与「重试」 |
| Steam 失败 | 启动检查、取票或认证失败 | 只保留一条失败文案，显示「重试」；`RetryButton` 是唯一动作 | 点「重试」重走取票与认证 |
| 昵称占用/非法 | 服务端返回 `DISPLAY_NAME_TAKEN` 或 `DISPLAY_NAME_INVALID` | 展开 `SteamNamePrompt`，收起「重试」；提示写入状态行 | 输入新名字提交，或点「退出」 |
| 顶号 | `SessionReplaced` 或重连时发现会话已被替换 | 停在登录页显示顶号文案，不自动重登，避免两个客户端互相顶号 | 玩家主动点提交或「重试」 |
| 退出 | 点 `ExitButton` | 关闭客户端 | — |

## 4. 校验与文案

- 手机号：去首尾空白，允许一个 `+` 前缀，其余全为数字，总位数 6–15；非法提示 `error.PHONE_INVALID`。
- 密码：8–32 个字符，且同时包含 ASCII 字母与数字；不合规提示 `error.PASSWORD_INVALID`。
- 确认密码：必须与密码完全一致；不一致提示 `ui.login.password_mismatch`。
- 展示名：去首尾空白后 2–20 个字符；非法提示 `error.DISPLAY_NAME_INVALID`，唯一性由服务端判定并返回 `error.DISPLAY_NAME_TAKEN`。
- 登录凭据错误统一使用服务端 `messageId=error.AUTH_FAILED.invalid_credentials` 的文案「手机号或密码错误」，不区分手机号未注册与密码错误。
- 注册字段全部必填；模式切换不保留确认密码与展示名之外的上一模式提示。

## 5. 数据与渠道来源

| 数据 | 来源 |
| --- | --- |
| 构建渠道 | `Platform.is_steam()` 与 `Platform.channel()` |
| 服务端地址 | `Net.default_url()`；Steam 构建按平台配置取值，缺失回落本机地址 |
| Steam 票据与昵称 | `Platform.sign_in()`、`Platform.retry_startup()` 的返回结果 |
| 登录状态 | `GameStore.auth_changed`、`GameStore.error_received`、`GameStore.login_required` |
| 本机续登令牌 | `SessionStore.saved_token()`（`client/autoload/session_store.gd`，`user://session.cfg`）；认证成功写入，会话重置与令牌失效时清除 |
| 连接状态 | `Net.connected`、`Net.disconnected` |
| 本地调试启动 | `LocalServer.enabled`、`LocalServer.auto_flow`、`LocalServer.server_ready`、`LocalServer.failed` |
| 错误文案 | `UIWording.error_text` / `UIWording.error_detail`；Steam 本地失败原因走 `ui.login.steam.*` |

- 认证消息统一经 `GameStore.login_password`、`GameStore.register_account`、`GameStore.login_token`、`GameStore.login_steam` 发出，页面不拼协议字面量。
- 顶号后连接会被主动停下：再次登录先 `Net.resume()` 再走连接回调，不自动重登。

## 6. 适配

- 页面内容固定 16:9 居中；桌面与 iPad 以 1280×720、iPhone 以 960×540 为设计基准。
- 表单固定宽 440，窄屏下由居中容器与安全区约束，不横向滚动。
- 输入框高度随设备档位抬升，触控端按主操作命中尺寸；文字与间距取 `UITheme` 令牌。

## 7. 关联

- 通用交互：[interactions.md](../interactions.md)
- 表单行：[components/README.md](../components/README.md)
- 大厅：[lobby.md](lobby.md)
