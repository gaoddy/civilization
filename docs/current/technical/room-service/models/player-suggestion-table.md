# player_suggestion 表

> 状态：已实现
> 迁移：`server/migrations/0001_baseline.sql`
> 代码：`server/crates/room-service/src/db.rs`、`server/crates/room-service/src/suggestion.rs`

## 用途

保存玩家从图鉴卡牌/英雄详情提交的建议。写接口需要会话令牌；运营直接改库维护处理状态与真正实现的描述，读接口按状态、分类筛选。

## 字段

| 字段 | 类型 | 说明 |
| --- | --- | --- |
| `suggestion_id` | `TEXT PRIMARY KEY` | 建议 id，形如 `s_<uuid>` |
| `account_id` | `TEXT NOT NULL` | 提交玩家，外键到 `account.account_id`，账号删除级联删除 |
| `kind` | `JSONB NOT NULL` | `{"category": "...", "targetId": "..."}`；`category` 取 `card` / `mechanic` / `skill` / `hero` / `other`，只有 `card`、`skill`、`hero` 带 `targetId` |
| `content` | `TEXT NOT NULL` | 建议正文，去首尾空白后 1–1000 字符 |
| `status` | `TEXT NOT NULL` | 默认 `pending`；取值 `pending` / `considering` / `accepted` / `rejected` / `implemented` |
| `implementation_note` | `TEXT` | 真正实现的描述；运营在状态改为 `implemented` 时填写，其余状态可为空 |
| `created_at` | `TIMESTAMPTZ(3) NOT NULL` | 创建时刻，由服务端 `Clock` 写入 |
| `updated_at` | `TIMESTAMPTZ(3) NOT NULL` | 最近更新时间；直接改库时由运营同步维护 |

- `kind` 只有 `card`、`skill`、`hero` 带 `targetId`；`mechanic`、`other` 不写该键。
- 正文长度由服务端与迁移 `CHECK` 双重约束。
- 状态值只增不改；新增状态需同时更新接口筛选、客户端文案与文档。

## 索引

| 索引 | 用途 |
| --- | --- |
| `player_suggestion_account_idx` | 按玩家查最近建议 |
| `player_suggestion_status_idx` | 读接口按状态筛选并倒序分页 |
| `player_suggestion_category_idx` | 读接口按分类筛选并倒序分页 |
| `player_suggestion_created_idx` | 无筛选时的倒序分页 |

## 读接口字段映射

- `kind.category` → `category`，`kind.targetId` → `targetId`。
- 读接口不返回 `account_id`，避免无鉴权接口暴露玩家标识。
