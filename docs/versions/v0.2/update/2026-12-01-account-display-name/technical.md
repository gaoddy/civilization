# 账号页入口与展示名改名技术方案

状态：已实现
关联需求：[R-SOC-ACCT-054 账号页入口与展示名改名](../../../../requirements/account-display-name.md)

## 1. 边界

- 只改账号页入口、展示名写入与登录时的建名校验；不改对局、匹配、天梯与好友算法。
- 展示名唯一性与冷却由服务端判定；客户端只做长度预校验与冷却展示。
- 项目未上线，直接修改 `0001_baseline.sql`，开发库重建，不写兼容迁移。

## 2. 协议

- 新增 c2s `SetDisplayName { displayName }`，`displayName` 长度 2–20。
- `AccountView` 增加 `displayNameChangeableAt: string | null`：可再次改名的时刻，`null` 表示立即可改；只用于展示。
- `ErrorCode` 新增 `DISPLAY_NAME_INVALID`、`DISPLAY_NAME_TAKEN`、`DISPLAY_NAME_COOLDOWN`；冷却错误用 `messageId=error.DISPLAY_NAME_COOLDOWN`，`messageParams` 携带剩余天数。
- `AuthRequest` 结构不变；Steam 首次登录重名时客户端在登录页收集新名字后用同一票据重发。
- 生成物 `protocol/generated/protocol.{rs,gd}`、`client/generated/protocol.gd` 与协议字段表随源提交。

## 3. 数据

- `account.display_name` 改为 `TEXT NOT NULL UNIQUE CHECK (char_length(display_name) BETWEEN 2 AND 20)`。
- 新增 `display_name_changed_at TIMESTAMPTZ(3)`，最近一次成功改名时刻；`NULL` 表示从未改名。
- 删除 `account_display_name_idx`；唯一约束承担查重。
- 默认名 `玩家N` 的 `N` 取 `account.ordinal`；插入时先写临时占位名，拿到序号后在同一事务内改为默认名，被占用则向后寻找空闲序号。

## 4. 服务端

### 4.1 账号存储

- `Account` 增加 `display_name_changed_at_ms: Option<u64>`；`AccountStore` 增加 `by_name: BTreeMap<String, String>` 维护名字到账号的占用关系。
- `login` / `login_steam`：仅新账号校验展示名（2–20、未占用）；已有账号直接返回缓存，不校验也不覆盖。
- `set_display_name(player_id, name, now_ms)`：校验长度 → 同名幂等且不刷新冷却 → 冷却判定 → 唯一判定 → 内存更新或数据库事务更新 → 返回 `AccountView`。
- 数据库写入使用 `SELECT ... FOR UPDATE` 串行化同一账号；唯一约束冲突映射为 `DISPLAY_NAME_TAKEN`，并在事务内兜底冷却判定。
- 常量：`MIN_DISPLAY_NAME_CHARS = 2`、`MAX_DISPLAY_NAME_CHARS = 20`、`DISPLAY_NAME_COOLDOWN_MS = 30 天`。

### 4.2 同步与广播

- `net.rs` 处理 `SetDisplayName`：账号写入成功后依次同步 `SessionStore`、`SocialStore`、当前连接会话；在房间内额外发送 `RoomCommand::SetDisplayName`，并调用 `notify_presence`。
- `RoomRegistry::set_display_name` 只在 `Phase::Lobby` 更新座位展示名并广播 `RoomUpdate`；对局内忽略，不刷新本局 `SeatInfo`。
- 会话、社交与房间同步使用服务端校验后的规范名（已去首尾空白），避免与账号表不一致。

## 5. 客户端

- 大厅左栏对所有构建注册「账号」入口。
- `GameStore.set_display_name(value)` 发送 `SetDisplayName`；`login_steam(ticket, persona, override_name)` 在 `override_name` 非空时优先使用。
- 账号页展示名行增加「修改」按钮；弹窗输入 2–20 字符，保存中禁用，成功由 `AccountView` 关闭弹窗，失败保留弹窗并在弹窗内提示（冷却带剩余天数）。
- 账号页读取 `displayNameChangeableAt` 计算冷却天数；冷却中禁用入口并显示提示。
- 手机号且未绑定 Steam 的账号隐藏绑定表单，显示已绑定掩码与「手机号为登录账号」。
- Steam 登录页收到 `DISPLAY_NAME_TAKEN` / `DISPLAY_NAME_INVALID` 时展开名字输入区与提交按钮，提交后用同一票据重发认证；其他错误仍走原有失败与重试。

## 6. 测试

- 服务端：`account` 单元测试覆盖首次改名、冷却边界、同名幂等、长度与默认名跳过占用；`tests/auth.rs`、`tests/steam_auth.rs` 覆盖建号重名、Steam 重名换名与重复登录不覆盖；`tests/display_name.rs` 覆盖好友 `FriendUpdate` 与房间 `RoomUpdate`；`tests/persistence.rs` 覆盖改名、冷却与唯一约束跨重启。
- 客户端：`ui_smoke_account.gd` 覆盖入口放开、改名弹窗、冷却禁用与手机号登录说明；`ui_smoke_login_steam.gd` 覆盖重名后输入新名字与重发。

## 7. 文档

- 更新 `docs/current/product/accounts-and-distribution.md`、`docs/current/product/ui/pages/lobby.md`、`docs/current/technical/room-service/README.md`、`docs/current/technical/room-service/models/account-table.md`、`docs/current/technical/steam-integration.md`。
- 开发与部署环境需重建数据库（`make db-reset`），旧数据不迁移。
