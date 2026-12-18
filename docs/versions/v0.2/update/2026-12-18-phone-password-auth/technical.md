# 手机号密码注册与登录技术方案

> 状态：已实现

## 1. 边界

- 改动范围：协议（`AuthRequest`、新增 `RegisterRequest`、错误码）、服务端账号存储与认证入口、客户端登录页与认证请求、主题文案、服务端与客户端测试、相关文档。
- 不改：Steam 登录、绑定手机号验证码流程、续登与顶号规则、好友/房间/对局逻辑。
- 项目未上线，直接修改 `0001_baseline.sql`，开发库重建（`make db-reset`），不写兼容迁移，不保留旧固定验证码登录。

## 2. 协议

- `AuthRequest` 手机号分支改为 `{ phone, password }`（移除 `code` 与 `displayName`）；令牌分支与 Steam 分支不变。
- 新增 c2s `RegisterRequest { phone, password, displayName }`，三项必填；`password` 8–32、`displayName` 1–20。
- `ErrorCode` 新增 `PASSWORD_INVALID`、`PHONE_TAKEN`。
  - 登录失败统一用 `AUTH_FAILED`，`messageId=error.AUTH_FAILED.invalid_credentials`，`messageParams` 为空。
  - 注册错误：`PHONE_INVALID`、`PASSWORD_INVALID`、`PHONE_TAKEN`、`DISPLAY_NAME_INVALID`、`DISPLAY_NAME_TAKEN` 沿用或新增既有文案 key。
- 注册成功不新增下行类型：服务端建号后直接签发会话，下行 `AuthResult`、`AccountView`、`AchievementState` 与登录成功一致。
- 生成物 `protocol/generated/protocol.rs`、`protocol/generated/protocol.gd`、`client/generated/protocol.gd`、协议字段表随源提交；同步更新 `protocol/samples/v1` 样例。

## 3. 数据

- `account` 表新增 `password_hash TEXT`（可空：Steam 账号与绑定手机号的 Steam 账号没有密码）。密码以 Argon2id（`argon2` crate 默认参数）加盐哈希保存，不存明文。
- 手机号唯一约束继续保证同一手机号只属于一个账号；Steam 账号绑定的手机号对密码注册视为已占用。
- 开发库与测试库重建，不迁移旧账号。

## 4. 服务端

### 4.1 密码规则与哈希

- 新增 `server/crates/room-service/src/password.rs`：`validate(password) -> bool`（8–32 字符且同时含 ASCII 字母与数字）、`hash_password`、`verify_password`。
- 哈希与校验通过 `tokio::task::spawn_blocking` 执行，不阻塞异步 executor，也不在持有 `AccountStore` 锁时执行。

### 4.2 账号存储

- `StoredAccount` / `Account` 增加 `password_hash: Option<String>`；`AccountView` 不下发密码字段。
- 新增 `AccountStore::register(phone, password_hash, display_name, now_ms)`：手机号已存在（含 Steam 绑定手机号）返回 `PHONE_TAKEN`；展示名校验复用建号规则（2–20、全局唯一）；内存与数据库模式结果一致。
- 新增 `AccountStore::phone_account(phone) -> Option<Account>` 供登录分支读取候选账号；验证在锁外完成。
- 删除旧的手机号验证码 `AccountStore::login`（Steam 登录 `login_steam` 保留）。
- 数据库：`create_password_account` 事务内查重手机号与展示名并写入哈希；唯一约束冲突映射为 `PHONE_TAKEN` / `DISPLAY_NAME_TAKEN`。

### 4.3 认证入口

- `net.rs` 处理 `AuthRequest::Variant0`：先取手机号账号、锁外校验密码；未注册、无密码或密码不匹配都返回 `AUTH_FAILED`（`error.AUTH_FAILED.invalid_credentials`）。
- `net.rs` 处理 `RegisterRequest`：校验手机号、密码、展示名；哈希后调用 `register`；随后签发会话。注册与登录成功后共用同一段会话建立逻辑（写连接表、顶号、下发 `AuthResult`/`AccountView`/`AchievementState`、接管房间与在线通知）。
- `SessionStore::authenticate_with` 手机号分支改为要求调用方给出已校验账号并只负责签发会话；移除 `DEV_SMS_CODE` 与验证码错误构造。
- 账号页 `RequestPhoneCode` / `BindPhone` 继续使用 `phone_code.rs` 的固定码，不受影响。
- `sim` 机器人认证改为手机号 + 固定开发密码：先 `RegisterRequest`，返回 `PHONE_TAKEN` 时改用 `AuthRequest` 登录。
- 服务端测试辅助 `authenticate` 改为注册并登录，各集成测试沿用。

## 5. 客户端

- `GameStore` 新增 `login_password(phone, password)` 与 `register_account(phone, password, display_name)`，分别发送 `AuthRequest` / `RegisterRequest`。
- `LoginPanel` 非 Steam 分支重构为「登录 / 注册」两种模式：
  - 登录：手机号、密码、提交按钮。
  - 注册：手机号、密码、确认密码、展示名、提交按钮与密码规则提示。
  - 密码与确认密码使用 `PasswordField`（遮罩输入 + 「显示 / 隐藏」切换按钮），注册模式同时显示两个密码输入框；模式切换保留已输入手机号、清空状态提示。
- `login.gd` 保存当前模式与待发送动作；提交前执行本地校验（手机号格式、密码规则、确认密码一致、展示名长度），失败只更新状态文案；连接建立后按模式发送对应消息；错误码映射到玩家文案并恢复提交。
- 本地调试自动流程：预填开发手机号、密码与展示名，自动先登录；返回 `AUTH_FAILED` 时自动切到注册并提交一次；其余失败展示提示。
- Steam 分支、续登、顶号与语言切换逻辑不变。
- 界面文案补齐 `client/text/{zh-Hans,en}.csv` 的登录/注册/错误 key，删除不再使用的验证码文案。

## 6. 测试

- 服务端：`tests/auth.rs` 覆盖注册成功登录、重复手机号、展示名重名、密码规则边界、错误凭据统一错误、旧验证码载荷被拒；`tests/common` 与各集成测试改用注册登录；`tests/persistence.rs` 覆盖账号与密码哈希跨重启；`account` / `password` 单元测试。
- 客户端：`ui_smoke_login_steam.gd` 更新开发登录断言（登录/注册切换、本地校验、登录与注册消息载荷）；`headless_game.gd` 改用注册登录。
- 命令：`make protocol`、`make protocol-check`、`make server-test-if-changed` 或受影响 crate 测试、`make lint`、`make client-check`、`make client-smoke SMOKE=login_steam`；数据库持久化测试 `make db-test`（数据库可用时）。

## 7. 文档

- 更新 `docs/current/product/accounts-and-distribution.md`、`docs/current/product/ui/pages/login.md`、`docs/current/technical/room-service/README.md`、`docs/current/technical/room-service/models/account-table.md`、`docs/current/technical/architecture/protocol.md`，生成物 `protocol-messages.md` 随协议生成。
- 上线前环境需重建数据库。
