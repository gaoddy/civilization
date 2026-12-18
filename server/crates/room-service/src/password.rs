//! 手机号密码登录的密码规则与 Argon2 哈希。
//!
//! 密码只存 Argon2id 哈希，不存明文；规则在客户端预校验后服务端仍执行同一判定。

use argon2::Argon2;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use protocol::server::ErrorMessage;
use uuid::Uuid;

use crate::error::error_message_with_id;

/// 密码最少字符数。
pub const MIN_PASSWORD_CHARS: usize = 8;

/// 密码最多字符数。
pub const MAX_PASSWORD_CHARS: usize = 32;

/// 密码规则：8–32 个字符，且同时包含 ASCII 字母与数字。
pub fn validate(password: &str) -> bool {
    let count = password.chars().count();
    if !(MIN_PASSWORD_CHARS..=MAX_PASSWORD_CHARS).contains(&count) {
        return false;
    }
    let has_letter = password.chars().any(|ch| ch.is_ascii_alphabetic());
    let has_digit = password.chars().any(|ch| ch.is_ascii_digit());
    has_letter && has_digit
}

/// 在阻塞线程外计算 Argon2id 哈希（含随机盐）。
///
/// # Errors
///
/// 哈希计算失败或阻塞任务异常时返回 `INTERNAL_ERROR`。
pub async fn hash_password(password: &str) -> Result<String, ErrorMessage> {
    let owned = password.to_string();
    tokio::task::spawn_blocking(move || hash_sync(&owned))
        .await
        .map_err(|_| hash_failure())?
}

/// 在阻塞线程外校验密码；哈希格式非法或任务异常按不匹配处理。
pub async fn verify_password(password: &str, hash: String) -> bool {
    let owned = password.to_string();
    tokio::task::spawn_blocking(move || verify_sync(&owned, &hash))
        .await
        .unwrap_or(false)
}

fn hash_sync(password: &str) -> Result<String, ErrorMessage> {
    // UUID v4 的 16 字节随机值作为盐，避免额外启用 rand_core 的 getrandom 特性。
    let salt_bytes = Uuid::new_v4();
    let salt = SaltString::encode_b64(salt_bytes.as_bytes()).map_err(|_| hash_failure())?;
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|_| hash_failure())
}

fn verify_sync(password: &str, hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

/// 登录凭据错误：手机号未注册与密码不匹配同一错误与文案，避免枚举账号。
pub fn invalid_credentials_error() -> ErrorMessage {
    error_message_with_id(
        "AUTH_FAILED",
        "error.AUTH_FAILED.invalid_credentials",
        &[],
        "手机号或密码错误",
        false,
    )
}

/// 注册密码不合规。
pub fn password_invalid_error() -> ErrorMessage {
    error_message_with_id(
        "PASSWORD_INVALID",
        "error.PASSWORD_INVALID",
        &[],
        "密码需为 8–32 位，且同时包含字母和数字",
        false,
    )
}

fn hash_failure() -> ErrorMessage {
    error_message_with_id(
        "INTERNAL_ERROR",
        "error.INTERNAL_ERROR",
        &[],
        "密码哈希计算失败",
        true,
    )
}

#[cfg(test)]
mod tests {
    use super::{hash_sync, validate, verify_sync};

    #[test]
    fn validate_enforces_length_and_composition() {
        assert!(validate("abc12345"));
        assert!(validate("a2345678"));
        assert!(!validate("abc1234"), "少于 8 位应拒绝");
        assert!(
            !validate(&format!("a1{}", "x".repeat(31))),
            "超过 32 位应拒绝"
        );
        assert!(!validate("abcdefgh"), "缺数字应拒绝");
        assert!(!validate("12345678"), "缺字母应拒绝");
        assert!(validate("abcd 1234"), "其他字符允许，只要同时含字母与数字");
    }

    #[test]
    fn hash_round_trip_and_rejects_wrong_password() {
        let hash = hash_sync("abc12345").expect("哈希应成功");
        assert_ne!(hash, "abc12345");
        assert!(verify_sync("abc12345", &hash));
        assert!(!verify_sync("abc12348", &hash), "不同密码不匹配");
        assert!(
            !verify_sync("abc12345", "not-a-hash"),
            "非法哈希按不匹配处理"
        );
    }
}
