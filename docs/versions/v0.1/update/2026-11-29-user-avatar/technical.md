# 玩家头像技术方案

状态：已实现
关联需求：[R-SOC-ACCT-049 玩家头像](../../../../requirements/user-avatar.md)

## 1. 边界

- 只新增「玩家头像」这一项账号外观；不改对局规则、房间阶段、匹配与积分。
- 对局内座位行继续使用英雄头像；玩家头像只出现在大厅、房间等待页、排行榜、个人主页与社交列表。
- 头像为固定集合，不做上传与审核。

## 2. 资源与内容

- 头像文件：`client/assets/common/characters/user_avatars/ua_<id>.png`，256×256 PNG；`default` 为默认徽记。
- id 取卡牌 id，默认头像 id 为 `default`；客户端不内置单独的 id 清单。
- `scripts/gen_client_data.py` 扫描上述目录得到 `avatars` 数组（只含 id），写入 `client-content.json`；内容版本随之变化，客户端重新拉取。
- 服务端通过内嵌的 `client-content.json` 读取合法头像 id，不硬编码列表。
- 客户端 `CardDB` 解析 `avatars`，提供 `user_avatar_ids()`；头像路径按 `ua_<id>.png` 约定拼接，缺图回退 `ua_default.png`。

## 3. 协议

- 新增 c2s `SetAvatar { avatarId }`：`avatarId` 为 1–64 字符。
- `AccountView` 增加 `avatarId: string`（未选择时为空串）。
- `PlayerProfile`、`Leaderboard.entries[]`、`RoomUpdate.players[]`、`FriendUpdate` 的 `friends` / `incoming` / `outgoing` / `recent`、`FriendRequestItem` 增加 `avatarId: string`。
- 不下发头像纹理，客户端按 id 取本地资源。
- 错误码复用现有 `BAD_PAYLOAD`（非法 id）与 `INTERNAL_ERROR`（写入失败）。

## 4. 服务端

### 4.1 数据

- `account` 表增加 `avatar_id TEXT NOT NULL DEFAULT ''`；项目未上线，直接改 `0001_baseline.sql`，开发库用 `make db-reset` 重建。
- `StoredAccount`、`load_accounts`、`find_account*`、`create_account*`、`bind_phone` 的列清单补 `avatar_id`。
- `Account` 增加 `avatar_id: String`；`AccountStore::set_avatar(player_id, avatar_id)` 校验 id 在内容清单内，写库并更新内存缓存。
- `Session` 增加 `avatar_id`，认证时从 `Account` 复制；`SessionStore::set_avatar` 同步在线会话，保证房间广播立即生效。
- `PlayerSlot` 增加 `avatar_id`，入房时从会话复制；机器人座位为空串。

### 4.2 视图

- `net.rs` 增加 `ClientMessage::SetAvatar` 分支：未认证返回 `AUTH_FAILED`，非法 id 返回 `BAD_PAYLOAD`，成功写账号并回 `AccountView`。
- `AccountView`、`PlayerProfile`、`Leaderboard`、`RoomUpdate`、`FriendUpdate` 的构建处补 `avatar_id`；缺失账号按空串下发。
- 成就、Steam 邀请、对局视图不改。

## 5. 客户端

### 5.1 组件

- 新增 `client/ui/business/user_avatar.gd`（`class_name UserAvatar extends AvatarFrame`）：
  - `static func create(avatar_id, size, border_color)`；
  - 路径按 `res://assets/common/characters/user_avatars/ua_<id>.png`；空 id 或资源缺失时取 `ua_default.png`；
  - 不显示首字回退，默认头像始终可加载。

### 5.2 状态与网络

- `GameStore` 增加 `avatar_id`；收到 `AccountView` 时更新并触发 `account_changed`。
- 增加 `set_avatar(avatar_id)` 发送 `SetAvatar`；保存过程由账号页维护本地进行中状态。
- 登录后服务端紧跟认证下发 `AccountView`，大厅玩家卡可直接取 `GameStore.avatar_id`。

### 5.3 页面

- 账号页新增「头像」板块，采用方向 2：
  - 当前头像 64px + 名称 + 「更换头像」按钮；
  - 弹窗内 5×5 网格（56px），选中项金色描边；
  - 「取消」关闭不改动，「保存」发送 `SetAvatar`，成功关闭并刷新，失败保留原头像并提示；
  - 加载中隐藏入口，加载失败显示重试。
- 大厅玩家卡、房间座位格、个人主页头部、排行榜行、好友行、好友申请行、最近对手行改用 `UserAvatar`；无数据时显示默认头像。
- 排行榜行在文字左侧加 24px 头像；好友与最近对手行同理。

### 5.4 文本

- 新增 `ui.account.avatar_title`、`ui.account.change_avatar`、`ui.account.avatar_picker_title`、`ui.account.avatar_save`、`ui.account.avatar_cancel`、`ui.account.avatar_saving`、`ui.account.avatar_failed`、`ui.avatar.default_name`。

## 6. 测试

- 协议：`make protocol` 与 `make protocol-check` 无差异；`cargo test --workspace` 通过。
- 服务端：新增 SetAvatar 持久化、非法 id 拒绝、房间/排行榜/个人主页携带头像的用例；重连后头像保持。
- 客户端：`make client-check`；账号页 smoke 覆盖打开弹窗、选中、保存、失败回退；`make ui-preview-check` 校验头像板块渲染。
- 端到端：两名玩家进同一房间，双方 `RoomUpdate` 携带对方头像 id。

## 7. 兼容与回滚

- 未上线，不保留旧协议兼容分支；客户端与服务端同批发布。
- 回滚：删除客户端侧入口与显示，服务端字段保留为空不影响旧逻辑。
