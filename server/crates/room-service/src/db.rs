//! PostgreSQL 基础设施：连接池、基线迁移与全部 SQL 落点。
//!
//! 本模块是服务端唯一的 SQL 所在处：`account` 与 `social` 只调用这里的方法，不拼
//! SQL。连接由入口装配，业务模块不读取环境变量。

use std::str::FromStr;
use std::time::Duration;

use chrono::{DateTime, NaiveDate, Utc};
use sqlx::postgres::{PgConnectOptions, PgPool, PgPoolOptions};
use sqlx::{Executor, FromRow};
use uuid::Uuid;

/// 数据库操作结果。
pub type DbResult<T> = Result<T, sqlx::Error>;

/// Unix epoch 毫秒转 UTC；超出可表示范围时退化为 epoch 起点。
pub fn ms_to_utc(ms: u64) -> DateTime<Utc> {
    i64::try_from(ms)
        .ok()
        .and_then(DateTime::<Utc>::from_timestamp_millis)
        .unwrap_or(DateTime::UNIX_EPOCH)
}

/// UTC 转 Unix epoch 毫秒；早于 epoch 的取值按 0 处理（本服务不产生此类时间）。
pub fn utc_to_ms(at: DateTime<Utc>) -> u64 {
    u64::try_from(at.timestamp_millis()).unwrap_or(0)
}

/// 账号行。手机号与 SteamID 各自可空但只少有一个非空，由表约束保证。
#[derive(Debug, Clone, FromRow)]
pub struct StoredAccount {
    pub account_id: String,
    pub phone: Option<String>,
    /// 手机号密码登录的 Argon2id 哈希；Steam 账号与仅绑定手机号的 Steam 账号为 None。
    pub password_hash: Option<String>,
    pub steam_id: Option<String>,
    pub player_code: String,
    pub display_name: String,
    /// 最近一次成功改名时刻；从未改名为 `None`，首次改名不受冷却。
    pub display_name_changed_at: Option<DateTime<Utc>>,
    /// 玩家头像 id；未选择时为空串，客户端回退默认头像。
    pub avatar_id: String,
    pub ordinal: i64,
}

/// 绑定手机号的结果。
#[derive(Debug)]
pub enum BindPhoneOutcome {
    /// 已绑定成功；账号已带新手机号。
    Bound(StoredAccount),
    /// 账号已绑定其他手机号，或目标手机号被其他账号占用。
    AlreadyBound,
    /// 账号不存在。
    NotFound,
}

/// 建号结果：新建账号、展示名已被占用或手机号已被占用（均不建号）。
#[derive(Debug)]
pub enum CreateAccountOutcome {
    Created(StoredAccount),
    DisplayNameTaken,
    /// 手机号已被其他账号占用（含仅绑定手机号的 Steam 账号）。
    PhoneTaken,
}

/// 改名结果。
#[derive(Debug)]
pub enum SetDisplayNameOutcome {
    Updated(StoredAccount),
    /// 展示名已被其他账号占用。
    Taken,
    /// 30 天冷却未结束；`changed_at` 为最近一次成功改名时刻。
    Cooldown {
        changed_at: DateTime<Utc>,
    },
    /// 账号不存在。
    NotFound,
}

/// 好友关系行。
#[derive(Debug, Clone, FromRow)]
pub struct StoredFriendship {
    pub player_id: String,
    pub friend_id: String,
}

/// 好友申请或发送记录行。
#[derive(Debug, Clone, FromRow)]
pub struct StoredRequest {
    pub from_account_id: String,
    pub to_account_id: String,
    pub sent_at: DateTime<Utc>,
}

/// 最近对局行。
#[derive(Debug, Clone, FromRow)]
pub struct StoredRecent {
    pub player_id: String,
    pub opponent_id: String,
    pub last_played_at: DateTime<Utc>,
}

/// 账号级成就解锁行。
#[derive(Debug, Clone, FromRow)]
pub struct StoredAchievement {
    pub account_id: String,
    pub achievement_id: String,
}

/// 房间邀请行。
#[derive(Debug, Clone, FromRow)]
pub struct StoredInvite {
    pub invite_id: String,
    pub from_account_id: String,
    pub to_account_id: String,
    pub room_id: String,
    pub room_code: String,
    pub expires_at: DateTime<Utc>,
}

/// 天梯积分行。
#[derive(Debug, Clone, FromRow)]
pub struct StoredRating {
    pub account_id: String,
    pub rating: i32,
    pub highest_rating: i32,
    pub updated_at: DateTime<Utc>,
}

/// 一条个人最近天梯战绩。
#[derive(Debug, Clone, FromRow)]
pub struct StoredRankedResult {
    pub placement: i16,
    pub rating_before: i32,
    pub rating_delta: i32,
    pub rating_after: i32,
    pub finished_at: DateTime<Utc>,
}

/// 排行榜候选行；`updated_at` 为空表示该账号还没有积分记录（按默认 1000）。
#[derive(Debug, Clone, FromRow)]
pub struct StoredLeaderboardRow {
    pub account_id: String,
    pub rating: i32,
    pub updated_at: Option<DateTime<Utc>>,
}

/// 宗师快照中的一行。
#[derive(Debug, Clone, FromRow)]
pub struct StoredMasterRank {
    pub account_id: String,
    pub rank: i32,
}

/// 玩家建议行；`kind` 的两个字段在查询时展开为列。
#[derive(Debug, Clone, FromRow)]
pub struct StoredSuggestion {
    pub suggestion_id: String,
    pub category: String,
    pub target_id: Option<String>,
    pub content: String,
    pub status: String,
    pub implementation_note: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// 待写入的一条天梯结算。
#[derive(Debug, Clone)]
pub struct NewRankedResult<'a> {
    pub account_id: &'a str,
    pub placement: i16,
    pub rating_before: i32,
    pub rating_delta: i32,
    pub rating_after: i32,
    /// 结算后的历史最高积分；首次扣分时仍保留初始 1000。
    pub highest_rating: i32,
}

/// 待写入的房间邀请。
#[derive(Debug, Clone)]
pub struct NewInvite<'a> {
    pub invite_id: &'a str,
    pub from: &'a str,
    pub to: &'a str,
    pub room_id: &'a str,
    pub room_code: &'a str,
    pub expires_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
}

/// 启动时一次性载入的社交数据。
#[derive(Debug, Default)]
pub struct StoredSocial {
    pub friendships: Vec<StoredFriendship>,
    pub requests: Vec<StoredRequest>,
    pub attempts: Vec<StoredRequest>,
    pub recent: Vec<StoredRecent>,
    pub invites: Vec<StoredInvite>,
}

/// PostgreSQL 连接池封装。
#[derive(Clone)]
pub struct Db {
    pool: PgPool,
}

impl std::fmt::Debug for Db {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Db").finish_non_exhaustive()
    }
}

impl Db {
    /// 连接数据库并执行基线迁移。
    ///
    /// # Errors
    ///
    /// DSN 非法、连接失败或迁移失败时返回错误文本。
    pub async fn connect(database_url: &str) -> Result<Self, String> {
        let pool = Self::pool(database_url, None).await?;
        let db = Self { pool };
        db.migrate().await?;
        Ok(db)
    }

    /// 连接数据库并为每个测试分配独立 schema，执行基线迁移。
    ///
    /// # Errors
    ///
    /// DSN 非法、建 schema 失败、连接失败或迁移失败时返回错误文本。
    pub async fn connect_in_schema(database_url: &str, schema: &str) -> Result<Self, String> {
        let bootstrap = PgPoolOptions::new()
            .max_connections(1)
            .acquire_timeout(Duration::from_secs(5))
            .connect(database_url)
            .await
            .map_err(|err| format!("连接数据库失败: {err}"))?;
        bootstrap
            .execute(
                format!(
                    "CREATE SCHEMA IF NOT EXISTS \"{}\"",
                    schema.replace('"', "")
                )
                .as_str(),
            )
            .await
            .map_err(|err| format!("创建 schema {schema} 失败: {err}"))?;
        bootstrap.close().await;

        let pool = Self::pool(database_url, Some(schema)).await?;
        let db = Self { pool };
        db.migrate().await?;
        Ok(db)
    }

    /// 只建连接池，不建立连接也不迁移；供就绪探针在数据库不可达时的测试使用。
    #[cfg(test)]
    pub(crate) fn lazy_for_test(database_url: &str) -> Result<Self, String> {
        let options = connect_options(database_url, None)?;
        Ok(Self {
            pool: PgPoolOptions::new()
                .max_connections(10)
                .acquire_timeout(Duration::from_secs(5))
                .connect_lazy_with(options),
        })
    }

    async fn pool(database_url: &str, schema: Option<&str>) -> Result<PgPool, String> {
        let options = connect_options(database_url, schema)?;
        PgPoolOptions::new()
            .max_connections(10)
            .acquire_timeout(Duration::from_secs(5))
            .connect_with(options)
            .await
            .map_err(|err| format!("连接数据库失败: {err}"))
    }

    /// 执行 `server/migrations` 下的基线迁移。
    ///
    /// # Errors
    ///
    /// 迁移失败时返回错误文本。
    pub async fn migrate(&self) -> Result<(), String> {
        build_migrator()
            .run(&self.pool)
            .await
            .map_err(|err| format!("执行数据库迁移失败: {err}"))
    }

    /// 执行 `SELECT 1`，供就绪探针使用。
    ///
    /// # Errors
    ///
    /// 查询失败时返回错误。
    pub async fn ping(&self) -> DbResult<()> {
        sqlx::query("SELECT 1")
            .execute(&self.pool)
            .await
            .map(|_| ())
    }

    /// 载入全部账号。
    ///
    /// # Errors
    ///
    /// 查询失败时返回错误。
    pub async fn load_accounts(&self) -> DbResult<Vec<StoredAccount>> {
        sqlx::query_as::<_, StoredAccount>(
            "SELECT account_id, phone, steam_id, player_code, display_name, display_name_changed_at, avatar_id, ordinal, password_hash
             FROM account ORDER BY ordinal",
        )
        .fetch_all(&self.pool)
        .await
    }

    /// 载入全部账号级成就解锁。
    ///
    /// # Errors
    ///
    /// 查询失败时返回错误。
    pub async fn load_achievements(&self) -> DbResult<Vec<StoredAchievement>> {
        sqlx::query_as::<_, StoredAchievement>(
            "SELECT account_id, achievement_id FROM account_achievement
             ORDER BY account_id, achievement_id",
        )
        .fetch_all(&self.pool)
        .await
    }

    /// 记录账号首次解锁；已存在时返回 `false`。
    ///
    /// # Errors
    ///
    /// 写入失败时返回错误。
    pub async fn insert_achievement(
        &self,
        account_id: &str,
        achievement_id: &str,
        at: DateTime<Utc>,
    ) -> DbResult<bool> {
        let result = sqlx::query(
            "INSERT INTO account_achievement (account_id, achievement_id, unlocked_at)
             VALUES ($1, $2, $3) ON CONFLICT DO NOTHING",
        )
        .bind(account_id)
        .bind(achievement_id)
        .bind(at)
        .execute(&self.pool)
        .await?;
        Ok(result.rows_affected() > 0)
    }

    /// 按手机号查账号。
    ///
    /// # Errors
    ///
    /// 查询失败时返回错误。
    pub async fn find_account(&self, phone: &str) -> DbResult<Option<StoredAccount>> {
        sqlx::query_as::<_, StoredAccount>(
            "SELECT account_id, phone, steam_id, player_code, display_name, display_name_changed_at, avatar_id, ordinal, password_hash
             FROM account WHERE phone = $1",
        )
        .bind(phone)
        .fetch_optional(&self.pool)
        .await
    }

    /// 按 SteamID 查账号。
    ///
    /// # Errors
    ///
    /// 查询失败时返回错误。
    pub async fn find_account_by_steam(&self, steam_id: &str) -> DbResult<Option<StoredAccount>> {
        sqlx::query_as::<_, StoredAccount>(
            "SELECT account_id, phone, steam_id, player_code, display_name, display_name_changed_at, avatar_id, ordinal, password_hash
             FROM account WHERE steam_id = $1",
        )
        .bind(steam_id)
        .fetch_optional(&self.pool)
        .await
    }

    /// 手机号密码注册建号：手机号与展示名都不得被占用，写入密码哈希。
    ///
    /// # Errors
    ///
    /// 事务或写入失败时返回错误；展示名或手机号已被占用映射为对应结果。
    pub async fn create_password_account(
        &self,
        phone: &str,
        password_hash: &str,
        display_name: &str,
        at: DateTime<Utc>,
    ) -> DbResult<CreateAccountOutcome> {
        let mut tx = self.pool.begin().await?;
        let phone_occupied: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM account WHERE phone = $1)")
                .bind(phone)
                .fetch_one(&mut *tx)
                .await?;
        if phone_occupied {
            tx.rollback().await?;
            return Ok(CreateAccountOutcome::PhoneTaken);
        }
        let name_occupied: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM account WHERE display_name = $1)")
                .bind(display_name)
                .fetch_one(&mut *tx)
                .await?;
        if name_occupied {
            tx.rollback().await?;
            return Ok(CreateAccountOutcome::DisplayNameTaken);
        }

        let account_id = format!("p_{}", Uuid::new_v4().simple());
        let inserted = sqlx::query_as::<_, StoredAccount>(
            "INSERT INTO account
                 (account_id, phone, password_hash, player_code, display_name, created_at, updated_at)
             VALUES ($1, $2, $3, nextval('player_code_seq')::text, $4, $5, $5)
             RETURNING account_id, phone, steam_id, player_code, display_name, display_name_changed_at, avatar_id, ordinal, password_hash",
        )
        .bind(&account_id)
        .bind(phone)
        .bind(password_hash)
        .bind(display_name)
        .bind(at)
        .fetch_one(&mut *tx)
        .await;

        match inserted {
            Ok(account) => {
                tx.commit().await?;
                Ok(CreateAccountOutcome::Created(account))
            }
            Err(error) => {
                tx.rollback().await?;
                match unique_violation_constraint(&error) {
                    Some("account_phone_key") => Ok(CreateAccountOutcome::PhoneTaken),
                    Some("account_display_name_key") => Ok(CreateAccountOutcome::DisplayNameTaken),
                    _ => Err(error),
                }
            }
        }
    }

    /// 按 SteamID 取账号，不存在则创建；默认展示名由 `display_name_seq` 生成。
    ///
    /// # Errors
    ///
    /// 事务或写入失败时返回错误。同一 SteamID 并发创建视为已存在，回查后返回；
    /// 显式展示名已被占用时返回 [`CreateAccountOutcome::DisplayNameTaken`]。
    pub async fn create_steam_account(
        &self,
        steam_id: &str,
        display_name: Option<&str>,
        at: DateTime<Utc>,
    ) -> DbResult<CreateAccountOutcome> {
        self.create_account_with_identity(None, Some(steam_id), display_name, at)
            .await
    }

    /// 两个身份入口共用的插入逻辑；恰有一个身份非空。
    async fn create_account_with_identity(
        &self,
        phone: Option<&str>,
        steam_id: Option<&str>,
        display_name: Option<&str>,
        at: DateTime<Utc>,
    ) -> DbResult<CreateAccountOutcome> {
        let mut tx = self.pool.begin().await?;
        if let Some(account) = fetch_account_identity(&mut *tx, phone, steam_id).await? {
            tx.commit().await?;
            return Ok(CreateAccountOutcome::Created(account));
        }

        let explicit_name = match display_name {
            Some(name) => {
                let occupied: bool = sqlx::query_scalar(
                    "SELECT EXISTS(SELECT 1 FROM account WHERE display_name = $1)",
                )
                .bind(name)
                .fetch_one(&mut *tx)
                .await?;
                if occupied {
                    tx.rollback().await?;
                    return Ok(CreateAccountOutcome::DisplayNameTaken);
                }
                Some(name.to_string())
            }
            None => None,
        };
        // 默认名依赖插入后生成的账号序号，先写入不会与真实名字冲突的占位名。
        let insert_name = explicit_name
            .clone()
            .unwrap_or_else(|| format!("pending-{}", &Uuid::new_v4().simple().to_string()[..8]));

        let account_id = format!("p_{}", Uuid::new_v4().simple());
        let inserted = sqlx::query_as::<_, StoredAccount>(
            "INSERT INTO account
                 (account_id, phone, steam_id, player_code, display_name, created_at, updated_at)
             VALUES ($1, $2, $3, nextval('player_code_seq')::text, $4, $5, $5)
             RETURNING account_id, phone, steam_id, player_code, display_name, display_name_changed_at, avatar_id, ordinal, password_hash",
        )
        .bind(&account_id)
        .bind(phone)
        .bind(steam_id)
        .bind(&insert_name)
        .bind(at)
        .fetch_one(&mut *tx)
        .await;

        let mut account = match inserted {
            Ok(account) => account,
            Err(error) => {
                tx.rollback().await?;
                if unique_violation_constraint(&error) == Some("account_display_name_key") {
                    return Ok(CreateAccountOutcome::DisplayNameTaken);
                }
                let existing = match (phone, steam_id) {
                    (Some(phone), _) => self.find_account(phone).await?,
                    (_, Some(steam_id)) => self.find_account_by_steam(steam_id).await?,
                    _ => None,
                };
                if let Some(account) = existing {
                    return Ok(CreateAccountOutcome::Created(account));
                }
                return Err(error);
            }
        };

        if explicit_name.is_none() {
            // 默认名按账号序号生成；被玩家自定义名占用时继续向后寻找空闲序号。
            let mut ordinal = account.ordinal;
            let limit = account.ordinal.saturating_add(10_000);
            loop {
                let candidate = format!("玩家{ordinal}");
                let occupied: bool = sqlx::query_scalar(
                    "SELECT EXISTS(SELECT 1 FROM account WHERE display_name = $1)",
                )
                .bind(&candidate)
                .fetch_one(&mut *tx)
                .await?;
                if !occupied {
                    account.display_name = candidate;
                    break;
                }
                ordinal = ordinal.saturating_add(1);
                if ordinal > limit {
                    tx.rollback().await?;
                    return Err(sqlx::Error::Protocol("默认展示名生成失败".to_string()));
                }
            }
            sqlx::query(
                "UPDATE account SET display_name = $2, updated_at = $3 WHERE account_id = $1",
            )
            .bind(&account.account_id)
            .bind(&account.display_name)
            .bind(at)
            .execute(&mut *tx)
            .await?;
        }

        tx.commit().await?;
        Ok(CreateAccountOutcome::Created(account))
    }

    /// 给 Steam 账号绑定手机号；同号重复请求幂等。
    ///
    /// # Errors
    ///
    /// 事务或写入失败时返回错误；唯一约束冲突映射为 [`BindPhoneOutcome::AlreadyBound`]。
    pub async fn bind_phone(
        &self,
        account_id: &str,
        phone: &str,
        at: DateTime<Utc>,
    ) -> DbResult<BindPhoneOutcome> {
        let mut tx = self.pool.begin().await?;
        let existing = sqlx::query_as::<_, StoredAccount>(
            "SELECT account_id, phone, steam_id, player_code, display_name, display_name_changed_at, avatar_id, ordinal, password_hash
             FROM account WHERE account_id = $1 FOR UPDATE",
        )
        .bind(account_id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(existing) = existing else {
            tx.rollback().await?;
            return Ok(BindPhoneOutcome::NotFound);
        };
        if existing.phone.as_deref() == Some(phone) {
            tx.commit().await?;
            return Ok(BindPhoneOutcome::Bound(existing));
        }
        if existing.phone.is_some() {
            tx.rollback().await?;
            return Ok(BindPhoneOutcome::AlreadyBound);
        }
        let occupied = sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM account WHERE phone = $1 AND account_id <> $2",
        )
        .bind(phone)
        .bind(account_id)
        .fetch_one(&mut *tx)
        .await?;
        if occupied > 0 {
            tx.rollback().await?;
            return Ok(BindPhoneOutcome::AlreadyBound);
        }

        let updated = sqlx::query_as::<_, StoredAccount>(
            "UPDATE account SET phone = $2, updated_at = $3 WHERE account_id = $1
             RETURNING account_id, phone, steam_id, player_code, display_name, display_name_changed_at, avatar_id, ordinal, password_hash",
        )
        .bind(account_id)
        .bind(phone)
        .bind(at)
        .fetch_one(&mut *tx)
        .await;
        match updated {
            Ok(account) => {
                tx.commit().await?;
                Ok(BindPhoneOutcome::Bound(account))
            }
            Err(error) => {
                tx.rollback().await?;
                if is_unique_violation(&error) {
                    Ok(BindPhoneOutcome::AlreadyBound)
                } else {
                    Err(error)
                }
            }
        }
    }

    /// 写入账号头像；账号不存在时返回 `None`。
    ///
    /// # Errors
    ///
    /// 写入失败时返回错误。
    pub async fn set_avatar(
        &self,
        account_id: &str,
        avatar_id: &str,
        at: DateTime<Utc>,
    ) -> DbResult<Option<StoredAccount>> {
        sqlx::query_as::<_, StoredAccount>(
            "UPDATE account SET avatar_id = $2, updated_at = $3 WHERE account_id = $1
             RETURNING account_id, phone, steam_id, player_code, display_name, display_name_changed_at, avatar_id, ordinal, password_hash",
        )
        .bind(account_id)
        .bind(avatar_id)
        .bind(at)
        .fetch_optional(&self.pool)
        .await
    }

    /// 写入账号展示名并记录改名时刻；事务内串行化同一账号的并发改名。
    ///
    /// 同名视为幂等成功，不刷新冷却。`cooldown_ms` 由调用方按产品规则给出。
    ///
    /// # Errors
    ///
    /// 事务或写入失败时返回错误；唯一约束冲突映射为 [`SetDisplayNameOutcome::Taken`]。
    pub async fn set_display_name(
        &self,
        account_id: &str,
        display_name: &str,
        cooldown_ms: u64,
        at: DateTime<Utc>,
    ) -> DbResult<SetDisplayNameOutcome> {
        let mut tx = self.pool.begin().await?;
        let existing = sqlx::query_as::<_, StoredAccount>(
            "SELECT account_id, phone, steam_id, player_code, display_name, display_name_changed_at, avatar_id, ordinal, password_hash
             FROM account WHERE account_id = $1 FOR UPDATE",
        )
        .bind(account_id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(existing) = existing else {
            tx.rollback().await?;
            return Ok(SetDisplayNameOutcome::NotFound);
        };
        if existing.display_name == display_name {
            tx.commit().await?;
            return Ok(SetDisplayNameOutcome::Updated(existing));
        }
        if let Some(changed_at) = existing.display_name_changed_at {
            let elapsed_ms = at
                .timestamp_millis()
                .saturating_sub(changed_at.timestamp_millis());
            if elapsed_ms < i64::try_from(cooldown_ms).unwrap_or(i64::MAX) {
                tx.rollback().await?;
                return Ok(SetDisplayNameOutcome::Cooldown { changed_at });
            }
        }
        let occupied: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM account WHERE display_name = $1 AND account_id <> $2)",
        )
        .bind(display_name)
        .bind(account_id)
        .fetch_one(&mut *tx)
        .await?;
        if occupied {
            tx.rollback().await?;
            return Ok(SetDisplayNameOutcome::Taken);
        }

        let updated = sqlx::query_as::<_, StoredAccount>(
            "UPDATE account SET display_name = $2, display_name_changed_at = $3, updated_at = $3
             WHERE account_id = $1
             RETURNING account_id, phone, steam_id, player_code, display_name, display_name_changed_at, avatar_id, ordinal, password_hash",
        )
        .bind(account_id)
        .bind(display_name)
        .bind(at)
        .fetch_one(&mut *tx)
        .await;
        match updated {
            Ok(account) => {
                tx.commit().await?;
                Ok(SetDisplayNameOutcome::Updated(account))
            }
            Err(error) => {
                tx.rollback().await?;
                if unique_violation_constraint(&error) == Some("account_display_name_key") {
                    Ok(SetDisplayNameOutcome::Taken)
                } else {
                    Err(error)
                }
            }
        }
    }

    /// 载入未过期的社交数据，并顺手清理过期申请、发送记录与邀请。
    ///
    /// # Errors
    ///
    /// 清理或查询失败时返回错误。
    pub async fn load_social(
        &self,
        request_cutoff: DateTime<Utc>,
        attempt_cutoff: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> DbResult<StoredSocial> {
        sqlx::query("DELETE FROM friend_request WHERE sent_at <= $1")
            .bind(request_cutoff)
            .execute(&self.pool)
            .await?;
        sqlx::query("DELETE FROM friend_request_attempt WHERE sent_at <= $1")
            .bind(attempt_cutoff)
            .execute(&self.pool)
            .await?;
        sqlx::query("DELETE FROM room_invite WHERE expires_at <= $1")
            .bind(now)
            .execute(&self.pool)
            .await?;

        Ok(StoredSocial {
            friendships: sqlx::query_as::<_, StoredFriendship>(
                "SELECT player_id, friend_id FROM friendship",
            )
            .fetch_all(&self.pool)
            .await?,
            requests: sqlx::query_as::<_, StoredRequest>(
                "SELECT from_account_id, to_account_id, sent_at
                 FROM friend_request WHERE sent_at > $1",
            )
            .bind(request_cutoff)
            .fetch_all(&self.pool)
            .await?,
            attempts: sqlx::query_as::<_, StoredRequest>(
                "SELECT from_account_id, to_account_id, sent_at
                 FROM friend_request_attempt WHERE sent_at > $1",
            )
            .bind(attempt_cutoff)
            .fetch_all(&self.pool)
            .await?,
            recent: sqlx::query_as::<_, StoredRecent>(
                "SELECT player_id, opponent_id, last_played_at
                 FROM recent_opponent ORDER BY player_id, last_played_at DESC, opponent_id",
            )
            .fetch_all(&self.pool)
            .await?,
            invites: sqlx::query_as::<_, StoredInvite>(
                "SELECT invite_id, from_account_id, to_account_id, room_id, room_code, expires_at
                 FROM room_invite WHERE expires_at > $1",
            )
            .bind(now)
            .fetch_all(&self.pool)
            .await?,
        })
    }

    /// 记录一次好友申请：申请行与发送记录在同一事务内写入。
    ///
    /// # Errors
    ///
    /// 事务或写入失败时返回错误。
    pub async fn record_request(&self, from: &str, to: &str, at: DateTime<Utc>) -> DbResult<()> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO friend_request (from_account_id, to_account_id, sent_at)
             VALUES ($1, $2, $3)
             ON CONFLICT (from_account_id, to_account_id)
             DO UPDATE SET sent_at = EXCLUDED.sent_at",
        )
        .bind(from)
        .bind(to)
        .bind(at)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO friend_request_attempt (from_account_id, to_account_id, sent_at)
             VALUES ($1, $2, $3)",
        )
        .bind(from)
        .bind(to)
        .bind(at)
        .execute(&mut *tx)
        .await?;
        tx.commit().await
    }

    /// 处理好友申请：同意时删除申请、建立双向关系并清空双方发送记录；拒绝只删申请。
    ///
    /// # Errors
    ///
    /// 事务或写入失败时返回错误。
    pub async fn respond_request(
        &self,
        to: &str,
        from: &str,
        accept: bool,
        at: DateTime<Utc>,
    ) -> DbResult<()> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("DELETE FROM friend_request WHERE from_account_id = $1 AND to_account_id = $2")
            .bind(from)
            .bind(to)
            .execute(&mut *tx)
            .await?;
        if accept {
            sqlx::query(
                "INSERT INTO friendship (player_id, friend_id, created_at)
                 VALUES ($1, $2, $3), ($2, $1, $3)
                 ON CONFLICT DO NOTHING",
            )
            .bind(to)
            .bind(from)
            .bind(at)
            .execute(&mut *tx)
            .await?;
            sqlx::query(
                "DELETE FROM friend_request_attempt
                 WHERE (from_account_id = $1 AND to_account_id = $2)
                    OR (from_account_id = $2 AND to_account_id = $1)",
            )
            .bind(to)
            .bind(from)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await
    }

    /// 删除好友：双向关系、两个方向的申请与发送记录一并清除。
    ///
    /// # Errors
    ///
    /// 事务或写入失败时返回错误。
    pub async fn remove_friendship(&self, a: &str, b: &str) -> DbResult<()> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "DELETE FROM friendship
             WHERE (player_id = $1 AND friend_id = $2)
                OR (player_id = $2 AND friend_id = $1)",
        )
        .bind(a)
        .bind(b)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "DELETE FROM friend_request
             WHERE (from_account_id = $1 AND to_account_id = $2)
                OR (from_account_id = $2 AND to_account_id = $1)",
        )
        .bind(a)
        .bind(b)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "DELETE FROM friend_request_attempt
             WHERE (from_account_id = $1 AND to_account_id = $2)
                OR (from_account_id = $2 AND to_account_id = $1)",
        )
        .bind(a)
        .bind(b)
        .execute(&mut *tx)
        .await?;
        tx.commit().await
    }

    /// 记录一局参与者，并只保留每人的最近 20 名对手。
    ///
    /// # Errors
    ///
    /// 事务或写入失败时返回错误。
    pub async fn record_match(&self, participants: &[String], at: DateTime<Utc>) -> DbResult<()> {
        let mut tx = self.pool.begin().await?;
        for player in participants {
            for opponent in participants {
                if player == opponent {
                    continue;
                }
                sqlx::query(
                    "INSERT INTO recent_opponent (player_id, opponent_id, last_played_at)
                     VALUES ($1, $2, $3)
                     ON CONFLICT (player_id, opponent_id)
                     DO UPDATE SET last_played_at = EXCLUDED.last_played_at",
                )
                .bind(player)
                .bind(opponent)
                .bind(at)
                .execute(&mut *tx)
                .await?;
            }
        }
        for player in participants {
            sqlx::query(
                "DELETE FROM recent_opponent
                 WHERE player_id = $1 AND opponent_id NOT IN (
                     SELECT opponent_id FROM recent_opponent
                     WHERE player_id = $1
                     ORDER BY last_played_at DESC, opponent_id
                     LIMIT 20
                 )",
            )
            .bind(player)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await
    }

    /// 写入房间邀请，并清理已过期邀请。
    ///
    /// # Errors
    ///
    /// 事务或写入失败时返回错误。
    pub async fn save_invite(&self, invite: &NewInvite<'_>) -> DbResult<()> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("DELETE FROM room_invite WHERE expires_at <= $1")
            .bind(invite.created_at)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "INSERT INTO room_invite
                 (invite_id, from_account_id, to_account_id, room_id, room_code, expires_at, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(invite.invite_id)
        .bind(invite.from)
        .bind(invite.to)
        .bind(invite.room_id)
        .bind(invite.room_code)
        .bind(invite.expires_at)
        .bind(invite.created_at)
        .execute(&mut *tx)
        .await?;
        tx.commit().await
    }

    /// 删除一条邀请（响应或撤回）。
    ///
    /// # Errors
    ///
    /// 删除失败时返回错误。
    pub async fn delete_invite(&self, invite_id: &str) -> DbResult<()> {
        sqlx::query("DELETE FROM room_invite WHERE invite_id = $1")
            .bind(invite_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// 载入全部已有天梯积分。
    ///
    /// # Errors
    ///
    /// 查询失败时返回错误。
    pub async fn load_ratings(&self) -> DbResult<Vec<StoredRating>> {
        sqlx::query_as::<_, StoredRating>(
            "SELECT account_id, rating, highest_rating, updated_at FROM account_rating",
        )
        .fetch_all(&self.pool)
        .await
    }

    /// 全服榜：所有账号按 `rating DESC, updated_at ASC, account_id ASC` 排序。
    ///
    /// 未结算账号按默认 1000 参与排序；`updated_at` 为空视为最后达到该分数，
    /// 因此排在已有同分记录之后。
    ///
    /// # Errors
    ///
    /// 查询失败时返回错误。
    pub async fn load_leaderboard(&self, limit: i64) -> DbResult<Vec<StoredLeaderboardRow>> {
        sqlx::query_as::<_, StoredLeaderboardRow>(
            "SELECT a.account_id,
                    COALESCE(r.rating, 1000)::INTEGER AS rating,
                    r.updated_at
             FROM account a
             LEFT JOIN account_rating r ON r.account_id = a.account_id
             ORDER BY rating DESC, r.updated_at ASC NULLS LAST, a.account_id ASC
             LIMIT $1",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await
    }

    /// 某个账号最近的若干局天梯战绩，按结束时间倒序。
    ///
    /// # Errors
    ///
    /// 查询失败时返回错误。
    pub async fn load_recent_results(
        &self,
        account_id: &str,
        limit: i64,
    ) -> DbResult<Vec<StoredRankedResult>> {
        sqlx::query_as::<_, StoredRankedResult>(
            "SELECT rr.placement, rr.rating_before, rr.rating_delta, rr.rating_after,
                    rm.finished_at
             FROM ranked_result rr
             JOIN ranked_match rm ON rm.match_id = rr.match_id
             WHERE rr.account_id = $1
             ORDER BY rm.finished_at DESC, rm.match_id DESC
             LIMIT $2",
        )
        .bind(account_id)
        .bind(limit)
        .fetch_all(&self.pool)
        .await
    }

    /// 最近一天宗师快照的日期。
    ///
    /// # Errors
    ///
    /// 查询失败时返回错误。
    pub async fn latest_master_day(&self) -> DbResult<Option<NaiveDate>> {
        sqlx::query_scalar::<_, NaiveDate>(
            "SELECT snapshot_day FROM master_snapshot
             ORDER BY snapshot_day DESC LIMIT 1",
        )
        .fetch_optional(&self.pool)
        .await
    }

    /// 指定日期的宗师快照。
    ///
    /// # Errors
    ///
    /// 查询失败时返回错误。
    pub async fn load_master_snapshot(&self, day: NaiveDate) -> DbResult<Vec<StoredMasterRank>> {
        sqlx::query_as::<_, StoredMasterRank>(
            "SELECT account_id, rank FROM master_snapshot
             WHERE snapshot_day = $1 ORDER BY rank",
        )
        .bind(day)
        .fetch_all(&self.pool)
        .await
    }

    /// 历史上进入过宗师快照的账号；用于计算历史最高段位。
    ///
    /// # Errors
    ///
    /// 查询失败时返回错误。
    pub async fn load_master_account_ids(&self) -> DbResult<Vec<String>> {
        sqlx::query_scalar::<_, String>(
            "SELECT DISTINCT account_id FROM master_snapshot ORDER BY account_id",
        )
        .fetch_all(&self.pool)
        .await
    }

    /// 写入某日宗师快照；同一天已有记录时不覆盖。
    ///
    /// # Errors
    ///
    /// 事务或写入失败时返回错误。
    pub async fn save_master_snapshot(
        &self,
        day: NaiveDate,
        rows: &[(String, u32)],
    ) -> DbResult<()> {
        let mut tx = self.pool.begin().await?;
        for (account_id, rank) in rows {
            sqlx::query(
                "INSERT INTO master_snapshot (snapshot_day, account_id, rank)
                 VALUES ($1, $2, $3) ON CONFLICT DO NOTHING",
            )
            .bind(day)
            .bind(account_id)
            .bind(i32::try_from(*rank).unwrap_or(i32::MAX))
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await
    }

    /// 单事务写入一局天梯：对局、8 条结果与账号积分更新。
    ///
    /// 积分更新只在值真正变化时刷新 `updated_at`，保持「同分先到先得」的语义。
    ///
    /// # Errors
    ///
    /// 事务或写入失败时返回错误。
    pub async fn settle_ranked_match(
        &self,
        match_id: &str,
        room_id: &str,
        seed: &str,
        finished_at: DateTime<Utc>,
        results: &[NewRankedResult<'_>],
    ) -> DbResult<()> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO ranked_match (match_id, room_id, finished_at, seed)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(match_id)
        .bind(room_id)
        .bind(finished_at)
        .bind(seed)
        .execute(&mut *tx)
        .await?;
        for row in results {
            sqlx::query(
                "INSERT INTO account_rating (account_id, rating, highest_rating, updated_at)
                 VALUES ($1, $2, $3, $4)
                 ON CONFLICT (account_id) DO UPDATE SET
                     rating = EXCLUDED.rating,
                     highest_rating = GREATEST(account_rating.highest_rating, EXCLUDED.highest_rating),
                     updated_at = CASE
                         WHEN account_rating.rating = EXCLUDED.rating
                         THEN account_rating.updated_at
                         ELSE EXCLUDED.updated_at
                     END",
            )
            .bind(row.account_id)
            .bind(row.rating_after)
            .bind(row.highest_rating)
            .bind(finished_at)
            .execute(&mut *tx)
            .await?;
            sqlx::query(
                "INSERT INTO ranked_result
                     (match_id, account_id, placement, rating_before, rating_delta, rating_after)
                 VALUES ($1, $2, $3, $4, $5, $6)",
            )
            .bind(match_id)
            .bind(row.account_id)
            .bind(row.placement)
            .bind(row.rating_before)
            .bind(row.rating_delta)
            .bind(row.rating_after)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await
    }

    /// 写入一条玩家建议；`category` 与 `target_id` 组装为 `kind` JSON 对象。
    ///
    /// `target_id` 为 `None` 时不写 `targetId` 键，供机制与其他分类使用。
    ///
    /// # Errors
    ///
    /// 写入失败时返回错误。
    pub async fn insert_suggestion(
        &self,
        suggestion_id: &str,
        account_id: &str,
        category: &str,
        target_id: Option<&str>,
        content: &str,
        at: DateTime<Utc>,
    ) -> DbResult<()> {
        let mut kind = serde_json::Map::new();
        kind.insert(
            "category".to_string(),
            serde_json::Value::String(category.to_string()),
        );
        if let Some(target_id) = target_id {
            kind.insert(
                "targetId".to_string(),
                serde_json::Value::String(target_id.to_string()),
            );
        }
        sqlx::query(
            "INSERT INTO player_suggestion
                 (suggestion_id, account_id, kind, content, status, created_at, updated_at)
             VALUES ($1, $2, $3::jsonb, $4, 'pending', $5, $5)",
        )
        .bind(suggestion_id)
        .bind(account_id)
        .bind(serde_json::Value::Object(kind).to_string())
        .bind(content)
        .bind(at)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// 查询建议游标所在行的排序键；游标不存在时返回 `None`。
    ///
    /// # Errors
    ///
    /// 查询失败时返回错误。
    pub async fn suggestion_cursor(
        &self,
        suggestion_id: &str,
    ) -> DbResult<Option<(DateTime<Utc>, String)>> {
        sqlx::query_as::<_, (DateTime<Utc>, String)>(
            "SELECT created_at, suggestion_id FROM player_suggestion
             WHERE suggestion_id = $1",
        )
        .bind(suggestion_id)
        .fetch_optional(&self.pool)
        .await
    }

    /// 按状态、分类与游标筛选建议，最新在前。
    ///
    /// `cursor` 为上一页最后一条的排序键；查询严格早于该行。
    ///
    /// # Errors
    ///
    /// 查询失败时返回错误。
    pub async fn load_suggestions(
        &self,
        status: Option<&str>,
        category: Option<&str>,
        cursor: Option<(DateTime<Utc>, &str)>,
        limit: i64,
    ) -> DbResult<Vec<StoredSuggestion>> {
        let (cursor_at, cursor_id) = match cursor {
            Some((at, id)) => (Some(at), Some(id)),
            None => (None, None),
        };
        sqlx::query_as::<_, StoredSuggestion>(
            "SELECT suggestion_id,
                    kind ->> 'category' AS category,
                    kind ->> 'targetId' AS target_id,
                    content,
                    status,
                    implementation_note,
                    created_at,
                    updated_at
             FROM player_suggestion
             WHERE ($1::text IS NULL OR status = $1)
               AND ($2::text IS NULL OR kind ->> 'category' = $2)
               AND ($3::timestamptz IS NULL OR (created_at, suggestion_id) < ($3, $4))
             ORDER BY created_at DESC, suggestion_id DESC
             LIMIT $5",
        )
        .bind(status)
        .bind(category)
        .bind(cursor_at)
        .bind(cursor_id)
        .bind(limit)
        .fetch_all(&self.pool)
        .await
    }
}

/// PostgreSQL 唯一约束冲突（SQLSTATE 23505）。
fn is_unique_violation(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .and_then(|error| error.code())
        .is_some_and(|code| code == "23505")
}

/// 唯一约束冲突命中的约束名；非唯一约束冲突返回 `None`。
fn unique_violation_constraint(error: &sqlx::Error) -> Option<&str> {
    let database_error = error.as_database_error()?;
    if database_error.code()? != "23505" {
        return None;
    }
    database_error.constraint()
}

async fn fetch_account_identity<'e, E>(
    executor: E,
    phone: Option<&str>,
    steam_id: Option<&str>,
) -> DbResult<Option<StoredAccount>>
where
    E: Executor<'e, Database = sqlx::Postgres>,
{
    sqlx::query_as::<_, StoredAccount>(
        "SELECT account_id, phone, steam_id, player_code, display_name, display_name_changed_at, avatar_id, ordinal, password_hash
         FROM account WHERE phone = $1 OR steam_id = $2
         LIMIT 1",
    )
    .bind(phone)
    .bind(steam_id)
    .fetch_optional(executor)
    .await
}

/// 删除测试 schema；仅供测试隔离使用。
///
/// # Errors
///
/// 连接或删除失败时返回错误文本。
pub async fn drop_schema(database_url: &str, schema: &str) -> Result<(), String> {
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(Duration::from_secs(5))
        .connect(database_url)
        .await
        .map_err(|err| format!("连接数据库失败: {err}"))?;
    let result = sqlx::query(&format!(
        "DROP SCHEMA IF EXISTS \"{}\" CASCADE",
        schema.replace('"', "")
    ))
    .execute(&pool)
    .await
    .map_err(|err| format!("删除 schema {schema} 失败: {err}"));
    pool.close().await;
    result.map(|_| ())
}

/// 单次连接的选项：事务池下关闭语句缓存，测试 schema 时固定 `search_path`。
fn connect_options(database_url: &str, schema: Option<&str>) -> Result<PgConnectOptions, String> {
    let mut options = PgConnectOptions::from_str(database_url)
        .map_err(|err| format!("DATABASE_URL 非法: {err}"))?;
    // PgBouncer 事务池不保证跨事务复用命名预处理语句；关闭语句缓存。
    options = options.statement_cache_capacity(0);
    if let Some(schema) = schema {
        options = options.options([("search_path", schema.to_string())]);
    }
    Ok(options)
}

/// 迁移器：事务池下会话级 advisory lock 会泄漏；单实例 + Recreate 保证同一时刻只有一个迁移者。
fn build_migrator() -> sqlx::migrate::Migrator {
    let mut migrator = sqlx::migrate!("../../migrations");
    migrator.set_locking(false);
    migrator
}

#[cfg(test)]
mod options_tests {
    use super::{build_migrator, connect_options};

    #[test]
    fn statement_cache_is_disabled_for_pgbouncer() {
        let options = connect_options("postgres://app:secret@pgbouncer:6432/civilization", None)
            .expect("DSN 应能解析");
        let rendered = format!("{options:?}");
        assert!(
            rendered.contains("statement_cache_capacity: 0"),
            "事务池下必须关闭语句缓存: {rendered}"
        );
    }

    #[test]
    fn migrations_run_without_session_lock() {
        assert!(
            !build_migrator().locking,
            "事务池下迁移不得使用会话级 advisory lock"
        );
    }
}
