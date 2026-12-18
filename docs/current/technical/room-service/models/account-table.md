# account 表

> 状态：已实现

本文记录 PostgreSQL 的 `account` 表定义与字段含义；不描述登录流程（见[房间服务与联网](../README.md)）。

## 原始定义

来源：`server/migrations/0001_baseline.sql`，`player_code_seq` 与 `account`。

```sql
CREATE SEQUENCE player_code_seq AS BIGINT START WITH 100000 MAXVALUE 999999 CYCLE;

CREATE TABLE account (
    account_id TEXT PRIMARY KEY,
    phone TEXT UNIQUE,
    -- 手机号密码登录的 Argon2id 哈希；Steam 账号与仅绑定手机号的 Steam 账号为 NULL。
    password_hash TEXT,
    steam_id TEXT UNIQUE,
    player_code TEXT NOT NULL UNIQUE CHECK (player_code ~ '^[0-9]{6}$'),
    display_name TEXT NOT NULL UNIQUE CHECK (char_length(display_name) BETWEEN 2 AND 20),
    -- 最近一次成功改名时刻；NULL 表示从未改名，首次改名不受冷却。
    display_name_changed_at TIMESTAMPTZ(3),
    avatar_id TEXT NOT NULL DEFAULT '',
    ordinal BIGINT GENERATED ALWAYS AS IDENTITY UNIQUE,
    created_at TIMESTAMPTZ(3) NOT NULL,
    updated_at TIMESTAMPTZ(3) NOT NULL,
    CHECK (phone IS NOT NULL OR steam_id IS NOT NULL)
);
```

## 字段说明

| `keypath` | 类型 | 说明 | 与产品的对应关系 |
| --- | --- | --- | --- |
| `account_id` | `text` | 账号标识，主键；服务内即 `playerId` | 不对外展示 |
| `phone` | `text` | 登录手机号，可空、唯一；同一手机号恢复同一账号 | 手机号登录凭据，不对外展示 |
| `password_hash` | `text` | Argon2id 密码哈希，可空；Steam 账号与仅绑定手机号的 Steam 账号为 `NULL` | 手机号密码登录校验，不下发客户端 |
| `steam_id` | `text` | Steam ID，可空、唯一；同一 Steam ID 恢复同一账号 | Steam 自动登录凭据，不对外展示 |
| `player_code` | `text` | 6 位数字玩家编号，唯一，`100000`–`999999` 循环分配 | 好友搜索、邀请与好友列表展示的玩家编号，见[好友](../../../product/systems/friends.md) |
| `display_name` | `text` | 展示名，2–20 个字符、全局唯一；建号后可按规则修改 | 大厅、房间座位、好友列表与排行榜展示的名字 |
| `display_name_changed_at` | `timestamptz(3)` | 最近一次成功改名时刻；`NULL` 表示从未改名 | 30 天改名冷却的计算起点 |
| `avatar_id` | `text` | 玩家头像 id，默认空串 | 大厅、房间座位、排行榜与社交列表展示的头像 |
| `ordinal` | `bigint` | 持久化自增序号，唯一 | 默认展示名 `玩家N` 的 `N` |
| `created_at` | `timestamptz(3)` | 创建时刻，由服务端 `Clock` 写入 | 不对外展示 |
| `updated_at` | `timestamptz(3)` | 最近更新时刻，由服务端 `Clock` 写入 | 不对外展示 |

## 主键、索引与约束

- 主键：`account_id`。
- 唯一：`phone`、`steam_id`、`player_code`、`display_name`、`ordinal`。
- 检查：`phone` 与 `steam_id` 至少一个非空；`player_code` 必须匹配 `^[0-9]{6}$`；`display_name` 的字符数须在 2–20 之间。
- 密码哈希：手机号密码注册的账号必须写入 `password_hash`；Steam 绑定手机号不写哈希，因此不能密码登录，且占用的手机号不能再注册。
- 展示名唯一约束 `account_display_name_key` 同时承担查重；不再单独建 `account_display_name_idx`。
- 编号来源：`player_code_seq` 从 `100000` 起、`999999` 封顶并循环；编号用尽时写入失败并返回 `INTERNAL_ERROR`。
- 默认展示名：建号时先写入临时占位名，取得 `ordinal` 后在同一事务内改为 `玩家{ordinal}`；被玩家自定义名占用时向后寻找空闲序号。
- 外键：其余表的玩家列均引用本表 `account_id`，删除账号时级联删除。
