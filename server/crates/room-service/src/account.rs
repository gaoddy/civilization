//! 账号身份：手机号 / SteamID → 稳定 `playerId` / 玩家编号 / 展示名。
//!
//! 数据库为唯一真相源；内存缓存保存全部已登录账号，启动时从库载入。同一手机号或
//! 同一 SteamID 重新登录恢复同一账号与玩家编号，展示名不在重新登录时被覆盖。
//! 一个账号可以有手机号与 SteamID 两个身份，至少有一个；绑定只允许 Steam 账号补绑
//! 手机号。

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use protocol::AccountView;
use protocol::server::ErrorMessage;
use uuid::Uuid;

use crate::auth::{PLAYER_CODE_END, PLAYER_CODE_START};
use crate::db::{
    BindPhoneOutcome, CreateAccountOutcome, Db, SetDisplayNameOutcome, StoredAccount, ms_to_utc,
    utc_to_ms,
};
use crate::error::{error_message, error_message_with_id};

/// 展示名最多保留的字符数；超出的 Steam 个人资料名截断。
pub const MAX_DISPLAY_NAME_CHARS: usize = 20;

/// 展示名最少字符数。
pub const MIN_DISPLAY_NAME_CHARS: usize = 2;

/// 成功改名后的冷却时长：30 天。
pub const DISPLAY_NAME_COOLDOWN_MS: u64 = 30 * 24 * 60 * 60 * 1000;

const DAY_MS: u64 = 24 * 60 * 60 * 1000;

/// 账号对外身份。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub player_id: String,
    pub player_code: String,
    /// 展示名。
    pub display_name: String,
    /// 最近一次成功改名时刻（Unix epoch 毫秒）；从未改名为 `None`。
    pub display_name_changed_at_ms: Option<u64>,
    /// 玩家头像 id；未选择时为空串。
    pub avatar_id: String,
    /// 已绑定的手机号；未绑定为 `None`。
    pub phone: Option<String>,
    /// 手机号密码登录的 Argon2id 哈希；Steam 账号与仅绑定手机号的 Steam 账号为 `None`。
    pub password_hash: Option<String>,
    /// 已绑定的 SteamID；非 Steam 账号为 `None`。
    pub steam_id: Option<String>,
}

/// 账号存储：数据库写穿 + 进程内缓存。
#[derive(Debug, Default)]
pub struct AccountStore {
    db: Option<Arc<Db>>,
    by_phone: BTreeMap<String, Account>,
    by_steam: BTreeMap<String, Account>,
    by_id: BTreeMap<String, Account>,
    /// 展示名 → player_id；建号与改名时保证全局唯一。
    by_name: BTreeMap<String, String>,
    /// 已分配的玩家编号；内存模式下保证不重复，数据库侧由唯一约束保证。
    codes: BTreeSet<String>,
    /// 已创建的账号数，只用于生成 `玩家N`；内存模式下不因清理而回退。
    ordinal: u64,
    next_code: u64,
    /// 账号级成就解锁：每个账号第一次达成的成就 id。
    achievements: BTreeMap<String, BTreeSet<String>>,
}

impl AccountStore {
    /// 内存模式，用于未配置数据库的开发与测试。
    pub fn new() -> Self {
        Self {
            db: None,
            by_phone: BTreeMap::new(),
            by_steam: BTreeMap::new(),
            by_id: BTreeMap::new(),
            by_name: BTreeMap::new(),
            codes: BTreeSet::new(),
            ordinal: 0,
            next_code: PLAYER_CODE_START,
            achievements: BTreeMap::new(),
        }
    }

    /// 从数据库载入全部账号到缓存。
    ///
    /// # Errors
    ///
    /// 查询失败时返回错误文本。
    pub async fn load(db: Arc<Db>) -> Result<Self, String> {
        let rows = db
            .load_accounts()
            .await
            .map_err(|err| format!("载入账号失败: {err}"))?;
        let mut store = Self {
            db: Some(db.clone()),
            ..Self::default()
        };
        for row in rows {
            store.cache_from_row(row);
        }
        let achievements = db
            .load_achievements()
            .await
            .map_err(|err| format!("载入账号成就失败: {err}"))?;
        for row in achievements {
            store
                .achievements
                .entry(row.account_id)
                .or_default()
                .insert(row.achievement_id);
        }
        Ok(store)
    }

    /// 按手机号取账号快照；登录校验在锁外执行，避免持有账号锁做哈希计算。
    pub fn phone_account(&self, phone: &str) -> Option<Account> {
        self.by_phone.get(phone).cloned()
    }

    /// 手机号密码注册：手机号与展示名都不得被占用，写入密码哈希。
    ///
    /// `display_name` 去首尾空白后须为 2–20 字符且全局唯一。
    ///
    /// # Errors
    ///
    /// 手机号已注册为 `PHONE_TAKEN`；展示名非法为 `DISPLAY_NAME_INVALID`，
    /// 已被占用为 `DISPLAY_NAME_TAKEN`；数据库写入失败返回 `INTERNAL_ERROR`。
    pub async fn register(
        &mut self,
        phone: &str,
        password_hash: String,
        display_name: &str,
        now_ms: u64,
    ) -> Result<Account, ErrorMessage> {
        if self.by_phone.contains_key(phone) {
            return Err(phone_taken_error());
        }
        let display_name = self.validate_new_display_name(display_name)?;
        let Some(db) = self.db.clone() else {
            return self.create_in_memory(
                Some(phone),
                None,
                Some(&display_name),
                Some(password_hash),
            );
        };
        let outcome = db
            .create_password_account(phone, &password_hash, &display_name, ms_to_utc(now_ms))
            .await
            .map_err(|err| storage_error(&err))?;
        match outcome {
            CreateAccountOutcome::Created(row) => Ok(self.cache_from_row(row)),
            CreateAccountOutcome::PhoneTaken => Err(phone_taken_error()),
            CreateAccountOutcome::DisplayNameTaken => Err(display_name_taken_error()),
        }
    }

    /// Steam 登录：按 SteamID 取已有账号，不存在则创建。
    ///
    /// `display_name` 来自 Steam 个人资料名，去空白并截断为 20 字符；为空时按持久化
    /// 序号生成 `玩家N`。已有账号保留原展示名。新账号的展示名须为 2–20 字符且全局
    /// 唯一，否则返回对应错误码。
    ///
    /// # Errors
    ///
    /// 展示名非法为 `DISPLAY_NAME_INVALID`，已被占用为 `DISPLAY_NAME_TAKEN`；
    /// 数据库写入失败时返回 `INTERNAL_ERROR`。
    pub async fn login_steam(
        &mut self,
        steam_id: &str,
        display_name: Option<&str>,
        now_ms: u64,
    ) -> Result<Account, ErrorMessage> {
        if let Some(account) = self.by_steam.get(steam_id) {
            return Ok(account.clone());
        }
        let display_name = match normalize_display_name(display_name) {
            Some(name) => Some(self.validate_new_display_name(&name)?),
            None => None,
        };
        let Some(db) = self.db.clone() else {
            return self.create_in_memory(None, Some(steam_id), display_name.as_deref(), None);
        };
        let outcome = db
            .create_steam_account(steam_id, display_name.as_deref(), ms_to_utc(now_ms))
            .await
            .map_err(|err| storage_error(&err))?;
        match outcome {
            CreateAccountOutcome::Created(row) => Ok(self.cache_from_row(row)),
            CreateAccountOutcome::DisplayNameTaken => Err(display_name_taken_error()),
            CreateAccountOutcome::PhoneTaken => Err(phone_taken_error()),
        }
    }

    /// 账号页面视图：绑定状态与掩码手机号，不暴露原始身份。
    /// 天梯字段由调用方按积分存储补全。
    pub fn view(&self, player_id: &str) -> Option<AccountView> {
        self.by_id.get(player_id).map(account_view)
    }

    /// 全部账号 id，按持久化序号（内存模式为创建顺序的 `BTreeMap` 顺序）。
    pub fn player_ids(&self) -> Vec<String> {
        self.by_id.keys().cloned().collect()
    }

    /// 账号展示名；账号不存在返回 `None`。
    pub fn display_name(&self, player_id: &str) -> Option<&str> {
        self.by_id
            .get(player_id)
            .map(|account| account.display_name.as_str())
    }

    /// 账号已解锁的成就 id，按 id 升序。
    pub fn unlocked_achievements(&self, player_id: &str) -> Vec<String> {
        self.achievements
            .get(player_id)
            .map(|ids| ids.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// 记录账号首次解锁一个成就；本账号已解锁时返回 `false`。
    ///
    /// 内存模式下只写缓存；数据库模式下先落库再更新缓存。落库失败时不更新缓存，
    /// 由调用方决定是否继续下发。
    ///
    /// # Errors
    ///
    /// 账号不存在或数据库写入失败时返回 `INTERNAL_ERROR`。
    pub async fn unlock_achievement(
        &mut self,
        player_id: &str,
        achievement_id: &str,
        now_ms: u64,
    ) -> Result<bool, ErrorMessage> {
        if !self.by_id.contains_key(player_id) {
            return Err(error_message("INTERNAL_ERROR", "账号不存在", false));
        }
        if self
            .achievements
            .get(player_id)
            .is_some_and(|ids| ids.contains(achievement_id))
        {
            return Ok(false);
        }
        let inserted = match self.db.clone() {
            Some(db) => db
                .insert_achievement(player_id, achievement_id, ms_to_utc(now_ms))
                .await
                .map_err(|err| storage_error(&err))?,
            None => true,
        };
        self.achievements
            .entry(player_id.to_string())
            .or_default()
            .insert(achievement_id.to_string());
        Ok(inserted)
    }

    /// 给 Steam 账号绑定手机号。
    ///
    /// 已绑定同一手机号幂等返回；已绑定其他手机号或手机号被其他账号占用返回
    /// `PHONE_ALREADY_BOUND`；非 Steam 账号不允许绑定。
    ///
    /// # Errors
    ///
    /// 账号不存在或数据库写入失败时为 `INTERNAL_ERROR`；其余见错误码说明。
    pub async fn bind_phone(
        &mut self,
        player_id: &str,
        phone: &str,
        now_ms: u64,
    ) -> Result<AccountView, ErrorMessage> {
        let Some(account) = self.by_id.get(player_id).cloned() else {
            return Err(error_message("INTERNAL_ERROR", "账号不存在", false));
        };
        if account.steam_id.is_none() {
            return Err(error_message(
                "INVALID_STAGE",
                "只有 Steam 账号可以绑定手机号",
                false,
            ));
        }
        if account.phone.as_deref() == Some(phone) {
            return Ok(account_view(&account));
        }
        if account.phone.is_some() || self.by_phone.contains_key(phone) {
            return Err(phone_already_bound_error());
        }

        let Some(db) = self.db.clone() else {
            let mut updated = account;
            updated.phone = Some(phone.to_string());
            self.cache_insert(updated.clone());
            return Ok(account_view(&updated));
        };

        let outcome = db
            .bind_phone(player_id, phone, ms_to_utc(now_ms))
            .await
            .map_err(|err| storage_error(&err))?;
        match outcome {
            BindPhoneOutcome::Bound(row) => Ok(account_view(&self.cache_from_row(row))),
            BindPhoneOutcome::AlreadyBound => Err(phone_already_bound_error()),
            BindPhoneOutcome::NotFound => Err(error_message("INTERNAL_ERROR", "账号不存在", false)),
        }
    }

    /// 设置账号头像；`avatar_id` 必须在内容下发清单内。
    ///
    /// 内存模式下只写缓存；数据库模式下先落库再更新缓存。
    ///
    /// # Errors
    ///
    /// 非法头像 id 为 `INVALID_REQUEST`；账号不存在或数据库写入失败为 `INTERNAL_ERROR`。
    pub async fn set_avatar(
        &mut self,
        player_id: &str,
        avatar_id: &str,
        now_ms: u64,
    ) -> Result<AccountView, ErrorMessage> {
        if !crate::content::avatar_ids()
            .iter()
            .any(|id| id == avatar_id)
        {
            return Err(error_message("BAD_PAYLOAD", "头像不存在", false));
        }
        let Some(account) = self.by_id.get(player_id).cloned() else {
            return Err(error_message("INTERNAL_ERROR", "账号不存在", false));
        };
        let Some(db) = self.db.clone() else {
            let mut updated = account;
            updated.avatar_id = avatar_id.to_string();
            self.cache_insert(updated.clone());
            return Ok(account_view(&updated));
        };
        let row = db
            .set_avatar(player_id, avatar_id, ms_to_utc(now_ms))
            .await
            .map_err(|err| storage_error(&err))?
            .ok_or_else(|| error_message("INTERNAL_ERROR", "账号不存在", false))?;
        Ok(account_view(&self.cache_from_row(row)))
    }

    /// 改账号展示名：2–20 字符、全局唯一、成功后 30 天冷却；同名幂等且不刷新冷却。
    ///
    /// 内存模式下只写缓存；数据库模式下先落库再更新缓存，冷却与唯一由数据库事务
    /// 串行化兜底。
    ///
    /// # Errors
    ///
    /// 展示名非法为 `DISPLAY_NAME_INVALID`，已被占用为 `DISPLAY_NAME_TAKEN`，
    /// 冷却未结束为 `DISPLAY_NAME_COOLDOWN`（`messageParams` 带剩余天数）；
    /// 账号不存在或数据库写入失败为 `INTERNAL_ERROR`。
    pub async fn set_display_name(
        &mut self,
        player_id: &str,
        display_name: &str,
        now_ms: u64,
    ) -> Result<AccountView, ErrorMessage> {
        let display_name = validate_display_name(display_name)?;
        let Some(account) = self.by_id.get(player_id).cloned() else {
            return Err(error_message("INTERNAL_ERROR", "账号不存在", false));
        };
        if display_name == account.display_name {
            return Ok(account_view(&account));
        }
        if let Some(changed_at_ms) = account.display_name_changed_at_ms {
            let elapsed_ms = now_ms.saturating_sub(changed_at_ms);
            if elapsed_ms < DISPLAY_NAME_COOLDOWN_MS {
                return Err(display_name_cooldown_error(changed_at_ms, now_ms));
            }
        }
        if self.name_occupied(&display_name, Some(player_id)) {
            return Err(display_name_taken_error());
        }
        let Some(db) = self.db.clone() else {
            let mut updated = account;
            updated.display_name = display_name;
            updated.display_name_changed_at_ms = Some(now_ms);
            self.cache_insert(updated.clone());
            return Ok(account_view(&updated));
        };
        let outcome = db
            .set_display_name(
                player_id,
                &display_name,
                DISPLAY_NAME_COOLDOWN_MS,
                ms_to_utc(now_ms),
            )
            .await
            .map_err(|err| storage_error(&err))?;
        match outcome {
            SetDisplayNameOutcome::Updated(row) => Ok(account_view(&self.cache_from_row(row))),
            SetDisplayNameOutcome::Taken => Err(display_name_taken_error()),
            SetDisplayNameOutcome::Cooldown { changed_at } => {
                Err(display_name_cooldown_error(utc_to_ms(changed_at), now_ms))
            }
            SetDisplayNameOutcome::NotFound => {
                Err(error_message("INTERNAL_ERROR", "账号不存在", false))
            }
        }
    }

    /// 新建账号的展示名校验：去空白、2–20 字符、未被占用。
    fn validate_new_display_name(&self, name: &str) -> Result<String, ErrorMessage> {
        let name = validate_display_name(name)?;
        if self.name_occupied(&name, None) {
            return Err(display_name_taken_error());
        }
        Ok(name)
    }

    /// 展示名是否被其他账号占用；`except` 为改名账号自身。
    fn name_occupied(&self, name: &str, except: Option<&str>) -> bool {
        self.by_name
            .get(name)
            .is_some_and(|player_id| Some(player_id.as_str()) != except)
    }

    /// 账号头像 id；账号不存在返回 `None`。
    pub fn avatar_id(&self, player_id: &str) -> Option<&str> {
        self.by_id
            .get(player_id)
            .map(|account| account.avatar_id.as_str())
    }

    /// 内存模式下的账号创建，编号与序号语义与持久化模式一致；默认名跳过已占用项。
    fn create_in_memory(
        &mut self,
        phone: Option<&str>,
        steam_id: Option<&str>,
        display_name: Option<&str>,
        password_hash: Option<String>,
    ) -> Result<Account, ErrorMessage> {
        let display_name = match display_name {
            Some(name) => {
                if self.name_occupied(name, None) {
                    return Err(display_name_taken_error());
                }
                name.to_string()
            }
            None => loop {
                self.ordinal = self.ordinal.saturating_add(1);
                let candidate = format!("玩家{}", self.ordinal);
                if !self.by_name.contains_key(&candidate) {
                    break candidate;
                }
            },
        };
        let account = Account {
            player_id: format!("p_{}", Uuid::new_v4().simple()),
            player_code: self.allocate_code(),
            display_name,
            display_name_changed_at_ms: None,
            avatar_id: String::new(),
            phone: phone.map(str::to_string),
            password_hash,
            steam_id: steam_id.map(str::to_string),
        };
        self.cache_insert(account.clone());
        Ok(account)
    }

    fn allocate_code(&mut self) -> String {
        for _ in 0..(PLAYER_CODE_END - PLAYER_CODE_START) {
            let code = format!("{:06}", self.next_code);
            self.next_code = if self.next_code + 1 >= PLAYER_CODE_END {
                PLAYER_CODE_START
            } else {
                self.next_code + 1
            };
            if self.codes.insert(code.clone()) {
                return code;
            }
        }
        // 90 万个编号耗尽属于不可恢复状态；保留最后一个编号而不是崩溃。
        format!("{:06}", self.next_code)
    }

    fn cache_from_row(&mut self, row: StoredAccount) -> Account {
        let account = Account {
            player_id: row.account_id,
            player_code: row.player_code,
            display_name: row.display_name,
            display_name_changed_at_ms: row.display_name_changed_at.map(utc_to_ms),
            avatar_id: row.avatar_id,
            phone: row.phone,
            password_hash: row.password_hash,
            steam_id: row.steam_id,
        };
        self.cache_insert(account.clone());
        account
    }

    fn cache_insert(&mut self, account: Account) {
        if let Some(old) = self.by_id.get(&account.player_id)
            && old.display_name != account.display_name
        {
            self.by_name.remove(&old.display_name);
        }
        self.by_name
            .insert(account.display_name.clone(), account.player_id.clone());
        self.codes.insert(account.player_code.clone());
        if let Some(phone) = &account.phone {
            self.by_phone.insert(phone.clone(), account.clone());
        }
        if let Some(steam_id) = &account.steam_id {
            self.by_steam.insert(steam_id.clone(), account.clone());
        }
        self.by_id.insert(account.player_id.clone(), account);
    }
}

/// 去空白并截断展示名；结果为空时返回 `None`，交由默认命名。
fn normalize_display_name(name: Option<&str>) -> Option<String> {
    let name = name?.trim();
    if name.is_empty() {
        return None;
    }
    Some(name.chars().take(MAX_DISPLAY_NAME_CHARS).collect())
}

/// 校验新展示名：去首尾空白后 2–20 个字符。
fn validate_display_name(name: &str) -> Result<String, ErrorMessage> {
    let name = name.trim();
    let chars = name.chars().count();
    if !(MIN_DISPLAY_NAME_CHARS..=MAX_DISPLAY_NAME_CHARS).contains(&chars) {
        return Err(error_message(
            "DISPLAY_NAME_INVALID",
            "展示名长度须为 2–20 个字符",
            false,
        ));
    }
    Ok(name.to_string())
}

fn display_name_taken_error() -> ErrorMessage {
    error_message_with_id(
        "DISPLAY_NAME_TAKEN",
        "error.DISPLAY_NAME_TAKEN",
        &[],
        "展示名已被其他账号使用",
        false,
    )
}

fn phone_taken_error() -> ErrorMessage {
    error_message_with_id(
        "PHONE_TAKEN",
        "error.PHONE_TAKEN",
        &[],
        "该手机号已注册",
        false,
    )
}

/// 冷却未结束：`messageParams` 带剩余天数，供客户端直接展示。
fn display_name_cooldown_error(changed_at_ms: u64, now_ms: u64) -> ErrorMessage {
    let elapsed_ms = now_ms.saturating_sub(changed_at_ms);
    let remaining_ms = DISPLAY_NAME_COOLDOWN_MS.saturating_sub(elapsed_ms);
    let days = remaining_ms.div_ceil(DAY_MS).max(1).to_string();
    error_message_with_id(
        "DISPLAY_NAME_COOLDOWN",
        "error.DISPLAY_NAME_COOLDOWN",
        &[days.as_str()],
        "展示名改名冷却未结束",
        false,
    )
}

fn account_view(account: &Account) -> AccountView {
    AccountView {
        player_id: account.player_id.clone(),
        player_code: account.player_code.clone(),
        display_name: account.display_name.clone(),
        display_name_changeable_at: account
            .display_name_changed_at_ms
            .map(|ms| ms_to_utc(ms.saturating_add(DISPLAY_NAME_COOLDOWN_MS))),
        avatar_id: account
            .avatar_id
            .parse()
            .expect("账号头像来自内容清单，长度不超过协议上限"),
        steam_bound: account.steam_id.is_some(),
        phone_bound: account.phone.is_some(),
        masked_phone: account.phone.as_deref().map(mask_phone),
        // 未结算账号按初始分与青铜展示；下发前由房间服务按积分存储补全。
        rating: u64::try_from(crate::rating::DEFAULT_RATING).unwrap_or(0),
        tier: crate::rating::TIERS[1].to_string(),
        highest_tier: crate::rating::TIERS[1].to_string(),
    }
}

/// 保留前 3 位与后 4 位，其余用 `*`；过短的号码整体掩码。
fn mask_phone(phone: &str) -> String {
    let chars: Vec<char> = phone.chars().collect();
    if chars.len() <= 7 {
        return "*".repeat(chars.len());
    }
    let head: String = chars[..3].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{head}{}{tail}", "*".repeat(chars.len() - 7))
}

fn storage_error(error: &sqlx::Error) -> ErrorMessage {
    error_message("INTERNAL_ERROR", &format!("账号存储失败: {error}"), true)
}

fn phone_already_bound_error() -> ErrorMessage {
    error_message(
        "PHONE_ALREADY_BOUND",
        "手机号已绑定其他账号或当前账号已绑定其他手机号",
        false,
    )
}

#[cfg(test)]
mod tests {
    use super::{AccountStore, DISPLAY_NAME_COOLDOWN_MS, mask_phone, normalize_display_name};

    #[tokio::test]
    async fn achievement_unlock_is_account_level_and_idempotent() {
        let mut store = AccountStore::new();
        let account = store
            .register("13800000001", "test-hash".to_string(), "玩家一号", 0)
            .await
            .expect("内存账号应创建成功");
        assert!(store.unlocked_achievements(&account.player_id).is_empty());
        assert!(
            store
                .unlock_achievement(&account.player_id, "genetics", 1)
                .await
                .expect("首次解锁应成功")
        );
        assert!(
            !store
                .unlock_achievement(&account.player_id, "genetics", 2)
                .await
                .expect("重复解锁应返回 false")
        );
        assert_eq!(
            store.unlocked_achievements(&account.player_id),
            vec!["genetics".to_string()]
        );
        assert!(
            store
                .unlock_achievement("p_missing", "genetics", 3)
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn avatar_requires_known_id_and_updates_view() {
        let mut store = AccountStore::new();
        let account = store
            .register("13800000002", "test-hash".to_string(), "玩家二号", 0)
            .await
            .expect("内存账号应创建成功");
        assert_eq!(
            store
                .view(&account.player_id)
                .expect("账号存在")
                .avatar_id
                .to_string(),
            ""
        );

        let view = store
            .set_avatar(&account.player_id, "davinci", 1)
            .await
            .expect("内容清单内的头像应写入成功");
        assert_eq!(view.avatar_id.to_string(), "davinci");
        assert_eq!(
            store.avatar_id(&account.player_id),
            Some("davinci"),
            "缓存应同步更新"
        );

        let error = store
            .set_avatar(&account.player_id, "not-an-avatar", 2)
            .await
            .expect_err("未知头像 id 应被拒绝");
        assert_eq!(error.code, protocol::ErrorCode::BadPayload);
        assert_eq!(
            store.avatar_id(&account.player_id),
            Some("davinci"),
            "拒绝后保留原头像"
        );
    }

    #[test]
    fn mask_phone_keeps_prefix_and_suffix() {
        assert_eq!(mask_phone("13800000000"), "138****0000");
        assert_eq!(mask_phone("1234567"), "*******");
    }

    #[tokio::test]
    async fn display_name_rename_enforces_uniqueness_and_cooldown() {
        let mut store = AccountStore::new();
        let first = store
            .register("13800000010", "test-hash".to_string(), "Ada", 0)
            .await
            .expect("内存账号应创建成功");
        let second = store
            .register("13800000011", "test-hash".to_string(), "Grace", 0)
            .await
            .expect("内存账号应创建成功");

        let error = store
            .set_display_name(&second.player_id, "Ada", 1)
            .await
            .expect_err("重名应被拒绝");
        assert_eq!(error.code, protocol::ErrorCode::DisplayNameTaken);

        // 新账号建号不算改名，首次改名不受冷却。
        let view = store
            .set_display_name(&first.player_id, "Ada L", 1)
            .await
            .expect("首次改名应成功");
        assert_eq!(view.display_name, "Ada L");
        assert!(
            view.display_name_changeable_at.is_some(),
            "应下发可再次改名时刻"
        );

        let error = store
            .set_display_name(&first.player_id, "Ada L2", 2)
            .await
            .expect_err("冷却期内应拒绝");
        assert_eq!(error.code, protocol::ErrorCode::DisplayNameCooldown);
        assert_eq!(
            error.message_params,
            vec!["30".to_string()],
            "剩余天数应随错误下发"
        );

        let view = store
            .set_display_name(&first.player_id, "Ada L2", DISPLAY_NAME_COOLDOWN_MS + 1)
            .await
            .expect("冷却结束后应允许改名");
        assert_eq!(view.display_name, "Ada L2");
    }

    #[tokio::test]
    async fn display_name_same_value_is_idempotent_without_refreshing_cooldown() {
        let mut store = AccountStore::new();
        let account = store
            .register("13800000012", "test-hash".to_string(), "Ada", 0)
            .await
            .expect("内存账号应创建成功");
        let first = store
            .set_display_name(&account.player_id, "Ada L", 1)
            .await
            .expect("改名应成功");
        let again = store
            .set_display_name(&account.player_id, "Ada L", DISPLAY_NAME_COOLDOWN_MS - 1)
            .await
            .expect("同名应幂等成功");
        assert_eq!(
            again.display_name_changeable_at,
            first.display_name_changeable_at
        );
    }

    #[tokio::test]
    async fn display_name_length_is_validated() {
        let mut store = AccountStore::new();
        let account = store
            .register("13800000013", "test-hash".to_string(), "Ada", 0)
            .await
            .expect("内存账号应创建成功");
        for invalid in ["A".to_string(), "一".repeat(21)] {
            let error = store
                .set_display_name(&account.player_id, invalid.as_str(), 1)
                .await
                .expect_err("非法长度应被拒绝");
            assert_eq!(error.code, protocol::ErrorCode::DisplayNameInvalid);
        }
    }

    #[tokio::test]
    async fn create_account_rejects_taken_name_and_default_name_skips_occupied() {
        let mut store = AccountStore::new();
        let first = store
            .register("13800000014", "test-hash".to_string(), "Ada", 0)
            .await
            .expect("内存账号应创建成功");
        let error = store
            .register("13800000015", "test-hash".to_string(), "Ada", 0)
            .await
            .expect_err("建号重名应被拒绝");
        assert_eq!(error.code, protocol::ErrorCode::DisplayNameTaken);

        // 手机号注册展示名必填；默认名「玩家N」由 Steam 首次登录生成，并跳过已占用项。
        store
            .set_display_name(&first.player_id, "玩家1", 1)
            .await
            .expect("首次改名应成功");
        let next = store
            .login_steam("steam-default", None, 0)
            .await
            .expect("默认名应能生成");
        assert_eq!(next.display_name, "玩家2");
    }

    #[test]
    fn display_name_is_trimmed_and_truncated() {
        assert_eq!(
            normalize_display_name(Some("  Ada  ")).as_deref(),
            Some("Ada")
        );
        assert_eq!(normalize_display_name(Some("   ")), None);
        let long = "一".repeat(30);
        assert_eq!(
            normalize_display_name(Some(&long))
                .expect("截断后应保留内容")
                .chars()
                .count(),
            20
        );
    }
}
