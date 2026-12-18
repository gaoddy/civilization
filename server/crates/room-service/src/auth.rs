//! 会话认证：手机号 + 密码登录、注册建号或令牌续登。
//!
//! 会话本身是进程内 `BTreeMap`，无 I/O：重启后需重新登录（同一手机号由
//! [`crate::account::AccountStore`] 恢复同一账号）。`playerId` 与 `token` 都是服务端
//! 生成的不可预测不透明串，不暴露手机号。过期会话在下次被访问或调用
//! [`SessionStore::purge_expired`] 时清除，M1 不跑后台清理任务。

use std::collections::BTreeMap;
use std::fmt;

use chrono::{DateTime, Utc};
use protocol::client::AuthRequest;
use protocol::server::{AuthResult, ErrorMessage};
use uuid::Uuid;

use crate::account::Account;
use crate::clock::Clock;
use crate::error::error_message_with_id;

/// 会话有效期：24 小时。
pub const SESSION_TTL_MS: u64 = 24 * 60 * 60 * 1000;

/// 玩家编号起点；编号为 6 位数字，范围 `100000..1000000`。
pub const PLAYER_CODE_START: u64 = 100_000;

/// 玩家编号上界（不含）。
pub const PLAYER_CODE_END: u64 = 1_000_000;

/// 认证成功后返回的会话。
#[derive(Clone, PartialEq, Eq)]
pub struct Session {
    /// 服务端生成的不透明玩家 id。
    pub player_id: String,
    /// 对外展示与好友搜索使用的 6 位数字编号。
    pub player_code: String,
    /// 续登令牌。
    pub token: String,
    /// 展示名；缺省时为 `玩家N`。
    pub display_name: String,
    /// 玩家头像 id；未选择时为空串。
    pub avatar_id: String,
    /// 过期时刻（Unix epoch 毫秒）。
    expires_at_ms: u64,
}

/// 手写 `Debug`：`token` 是 24 小时有效的明文续登凭证，任何 `{:?}` 都不得泄漏。
impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Session")
            .field("player_id", &self.player_id)
            .field("player_code", &self.player_code)
            .field("token", &"<redacted>")
            .field("display_name", &self.display_name)
            .field("avatar_id", &self.avatar_id)
            .field("expires_at_ms", &self.expires_at_ms)
            .finish()
    }
}

impl Session {
    /// 会话过期时刻（Unix epoch 毫秒）。
    pub fn expires_at_ms(&self) -> u64 {
        self.expires_at_ms
    }

    /// 构造对应的下行 [`AuthResult`]。
    pub fn auth_result(&self) -> AuthResult {
        AuthResult {
            expires_at: to_utc(self.expires_at_ms),
            player_code: self.player_code.clone(),
            player_id: self.player_id.clone(),
            token: self.token.clone(),
        }
    }
}

/// 进程内会话存储。
#[derive(Debug, Default)]
pub struct SessionStore {
    by_player: BTreeMap<String, Session>,
    by_token: BTreeMap<String, String>,
}

impl SessionStore {
    /// 创建空存储。
    pub fn new() -> Self {
        Self::default()
    }

    /// 认证一次请求。
    ///
    /// 内存模式的完整入口：手机号分支按本进程序号分配身份。接入数据库时由调用方
    /// 先经 `AccountStore` 解析账号，再用 [`SessionStore::authenticate_with`]。
    ///
    /// # Errors
    ///
    /// 返回带稳定错误码的 [`ErrorMessage`]，见 [`SessionStore::authenticate_with`]。
    pub fn authenticate(
        &mut self,
        req: &AuthRequest,
        clock: &dyn Clock,
    ) -> Result<Session, ErrorMessage> {
        self.authenticate_with(req, clock, None)
    }

    /// 认证一次请求，`account` 为调用方已解析的持久化账号。
    ///
    /// - 手机号分支：调用方须先校验手机号与密码并解析出账号，缺失账号即凭据错误。
    /// - 令牌分支：按令牌查到会话且未过期才成功，否则 `TOKEN_EXPIRED`。
    /// - Steam 分支：身份由调用方验票后解析为 `account`，本方法只签发会话。
    ///
    /// # Errors
    ///
    /// 手机号凭据错误 `AUTH_FAILED`，令牌无效或过期 `TOKEN_EXPIRED`，Steam 分支缺少
    /// 已解析账号时 `STEAM_AUTH_FAILED`；三者都不可原样重试。
    pub fn authenticate_with(
        &mut self,
        req: &AuthRequest,
        clock: &dyn Clock,
        account: Option<Account>,
    ) -> Result<Session, ErrorMessage> {
        match req {
            AuthRequest::Variant0 {
                phone: _,
                password: _,
            } => {
                // 手机号与密码已由调用方在锁外校验；这里只签发会话。
                let Some(account) = account else {
                    return Err(crate::password::invalid_credentials_error());
                };
                Ok(self.issue(account, clock))
            }
            AuthRequest::Variant1 { token, .. } => {
                let Some(player_id) = self.by_token.get(token).cloned() else {
                    return Err(token_expired());
                };
                let Some(session) = self.by_player.get(&player_id).cloned() else {
                    // 孤立令牌：会话已不在，顺手清掉。
                    self.by_token.remove(token);
                    return Err(token_expired());
                };
                if clock.now_ms() >= session.expires_at_ms {
                    // 过期会话在被访问时即从两张表移除，避免无界增长。
                    self.by_player.remove(&player_id);
                    self.by_token.remove(token);
                    return Err(token_expired());
                }
                Ok(session)
            }
            AuthRequest::Variant2 { .. } => {
                let Some(account) = account else {
                    return Err(error_message_with_id(
                        "STEAM_AUTH_FAILED",
                        "error.STEAM_AUTH_FAILED",
                        &[],
                        "Steam 身份未解析",
                        true,
                    ));
                };
                Ok(self.issue(account, clock))
            }
        }
    }

    /// 用已解析账号签发会话（注册成功后直接登录）。
    pub fn issue_account(&mut self, account: Account, clock: &dyn Clock) -> Session {
        self.issue(account, clock)
    }

    /// 用已解析账号签发会话；编号登记与会话表写入只在这里。
    ///
    /// 同一账号只保留最新登录签发的令牌：旧令牌在写入新会话前即从 `by_token` 移除，
    /// 此后用它认证返回 `TOKEN_EXPIRED`。令牌续登不经过这里，不轮换令牌。
    fn issue(&mut self, account: Account, clock: &dyn Clock) -> Session {
        if let Some(previous) = self.by_player.get(&account.player_id) {
            self.by_token.remove(&previous.token);
        }
        let session = Session {
            player_id: account.player_id,
            player_code: account.player_code,
            token: Uuid::new_v4().simple().to_string(),
            display_name: account.display_name,
            avatar_id: account.avatar_id,
            expires_at_ms: clock.now_ms().saturating_add(SESSION_TTL_MS),
        };

        self.by_token
            .insert(session.token.clone(), session.player_id.clone());
        self.by_player
            .insert(session.player_id.clone(), session.clone());
        session
    }

    /// 同步在线会话的头像；会话不存在时返回 `None`（离线账号只落库）。
    pub fn set_avatar(&mut self, player_id: &str, avatar_id: &str) -> Option<Session> {
        let session = self.by_player.get_mut(player_id)?;
        session.avatar_id = avatar_id.to_string();
        Some(session.clone())
    }

    /// 同步在线会话的展示名；会话不存在时返回 `None`（离线账号只落库）。
    pub fn set_display_name(&mut self, player_id: &str, display_name: &str) -> Option<Session> {
        let session = self.by_player.get_mut(player_id)?;
        session.display_name = display_name.to_string();
        Some(session.clone())
    }

    /// 清除所有已过期会话，返回清除的会话条数。
    ///
    /// 先收集过期令牌再逐个移除，避免边遍历边修改表。
    pub fn purge_expired(&mut self, clock: &dyn Clock) -> usize {
        let now = clock.now_ms();
        let expired: Vec<String> = self
            .by_token
            .iter()
            .filter(|(_, player_id)| {
                self.by_player
                    .get(*player_id)
                    .is_none_or(|session| now >= session.expires_at_ms)
            })
            .map(|(token, _)| token.clone())
            .collect();

        for token in &expired {
            if let Some(player_id) = self.by_token.remove(token) {
                self.by_player.remove(&player_id);
            }
        }
        expired.len()
    }

    /// 当前活跃会话数（测试与指标用）。
    pub fn created_sessions(&self) -> u64 {
        self.by_player.len() as u64
    }
}

fn token_expired() -> ErrorMessage {
    error_message_with_id(
        "TOKEN_EXPIRED",
        "error.TOKEN_EXPIRED.invalid_token",
        &[],
        "令牌无效或已过期",
        false,
    )
}

/// Unix epoch 毫秒转 UTC 时间；超出可表示范围时退化为 epoch 起点。
fn to_utc(ms: u64) -> DateTime<Utc> {
    i64::try_from(ms)
        .ok()
        .and_then(DateTime::<Utc>::from_timestamp_millis)
        .unwrap_or(DateTime::UNIX_EPOCH)
}
