//! 手机号 + 密码注册与登录的服务端行为：注册即登录、凭据校验与输入规则。

mod common;

use common::RawClient;
use protocol::{ErrorCode, ErrorMessage, ServerMessage};
use serde_json::json;

/// 发送一条上行消息并等待首个 `AuthResult` 或 `Error`。
async fn request(client: &mut RawClient, kind: &str, payload: serde_json::Value) -> AuthOutcome {
    client.send(kind, payload).await;
    loop {
        let (_, message) = client.recv().await.expect("等待认证结果时连接关闭");
        match message {
            ServerMessage::AuthResult(result) => return AuthOutcome::Ok(result),
            ServerMessage::Error(error) => return AuthOutcome::Err(error),
            _ => {}
        }
    }
}

enum AuthOutcome {
    Ok(protocol::AuthResult),
    Err(ErrorMessage),
}

impl AuthOutcome {
    fn expect_ok(self, label: &str) -> protocol::AuthResult {
        match self {
            Self::Ok(result) => result,
            Self::Err(error) => {
                panic!("{label} 应成功，实际返回 {}：{}", error.code, error.message)
            }
        }
    }

    fn expect_err(self, label: &str) -> ErrorMessage {
        match self {
            Self::Err(error) => error,
            Self::Ok(_) => panic!("{label} 应被拒绝，实际认证成功"),
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn register_logs_in_and_login_restores_same_account() {
    let addr = common::start_server().await;

    let mut first = RawClient::connect(addr).await;
    let registered = request(
        &mut first,
        "RegisterRequest",
        json!({
            "phone": "13800000001",
            "password": "Test12345",
            "displayName": " 新玩家 ",
        }),
    )
    .await
    .expect_ok("首次注册");
    assert_eq!(registered.player_code.len(), 6);

    let mut second = RawClient::connect(addr).await;
    let logged_in = request(
        &mut second,
        "AuthRequest",
        json!({
            "phone": "13800000001",
            "password": "Test12345",
        }),
    )
    .await
    .expect_ok("密码登录");
    assert_eq!(logged_in.player_id, registered.player_id);
    assert_eq!(logged_in.player_code, registered.player_code);
    assert_ne!(logged_in.token, registered.token);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn wrong_credentials_share_one_error() {
    let addr = common::start_server().await;

    let mut client = RawClient::connect(addr).await;
    let client_marker = request(
        &mut client,
        "RegisterRequest",
        json!({
            "phone": "13800000002",
            "password": "Test12345",
            "displayName": "甲玩家",
        }),
    )
    .await
    .expect_ok("注册")
    .player_code;

    let mut wrong = RawClient::connect(addr).await;
    let wrong_pwd = format!("{}x", "Test12345");
    let wrong_error = request(
        &mut wrong,
        "AuthRequest",
        json!({
            "phone": "13800000002",
            "password": wrong_pwd,
        }),
    )
    .await
    .expect_err("错误密码");
    assert_eq!(wrong_error.code, ErrorCode::AuthFailed);
    assert_eq!(
        wrong_error.message_id,
        "error.AUTH_FAILED.invalid_credentials"
    );
    assert!(!wrong_error.retryable);

    let mut unknown = RawClient::connect(addr).await;
    let unknown_error = request(
        &mut unknown,
        "AuthRequest",
        json!({
            "phone": "13800000003",
            "password": "Test12345",
        }),
    )
    .await
    .expect_err("未注册手机号");
    assert_eq!(unknown_error.code, wrong_error.code);
    assert_eq!(unknown_error.message_id, wrong_error.message_id);
    assert_eq!(unknown_error.message_params, wrong_error.message_params);
    assert_eq!(client_marker.len(), 6);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn register_rejects_duplicate_phone_and_taken_name() {
    let addr = common::start_server().await;

    let mut first = RawClient::connect(addr).await;
    request(
        &mut first,
        "RegisterRequest",
        json!({
            "phone": "13800000010",
            "password": "Test12345",
            "displayName": "唯一名",
        }),
    )
    .await
    .expect_ok("首次注册");

    let mut duplicate_phone = RawClient::connect(addr).await;
    let error = request(
        &mut duplicate_phone,
        "RegisterRequest",
        json!({
            "phone": "13800000010",
            "password": "Test12345",
            "displayName": "另一个名",
        }),
    )
    .await
    .expect_err("重复手机号");
    assert_eq!(error.code, ErrorCode::PhoneTaken);
    assert_eq!(error.message_id, "error.PHONE_TAKEN");

    let mut taken_name = RawClient::connect(addr).await;
    let error = request(
        &mut taken_name,
        "RegisterRequest",
        json!({
            "phone": "13800000011",
            "password": "Test12345",
            "displayName": "唯一名",
        }),
    )
    .await
    .expect_err("重名展示名");
    assert_eq!(error.code, ErrorCode::DisplayNameTaken);

    // 被拒的注册不创建账号：用该手机号与密码登录仍失败。
    let mut login = RawClient::connect(addr).await;
    let error = request(
        &mut login,
        "AuthRequest",
        json!({
            "phone": "13800000011",
            "password": "Test12345",
        }),
    )
    .await
    .expect_err("失败注册不应建号");
    assert_eq!(error.code, ErrorCode::AuthFailed);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn register_validates_input_on_server() {
    let addr = common::start_server().await;

    for (label, payload, expected) in [
        (
            "短密码",
            json!({ "phone": "13800000020", "password": "abc123", "displayName": "合法名" }),
            ErrorCode::PasswordInvalid,
        ),
        (
            "纯数字密码",
            json!({ "phone": "13800000020", "password": "1".repeat(10), "displayName": "合法名" }),
            ErrorCode::PasswordInvalid,
        ),
        (
            "纯字母密码",
            json!({ "phone": "13800000020", "password": "a".repeat(10), "displayName": "合法名" }),
            ErrorCode::PasswordInvalid,
        ),
        (
            "超长密码",
            json!({ "phone": "13800000020", "password": format!("a1{}", "x".repeat(31)), "displayName": "合法名" }),
            ErrorCode::PasswordInvalid,
        ),
        (
            "单字展示名",
            json!({ "phone": "13800000020", "password": "Test12345", "displayName": "甲" }),
            ErrorCode::DisplayNameInvalid,
        ),
        (
            "非法手机号",
            json!({ "phone": "138 0000", "password": "Test12345", "displayName": "合法名" }),
            ErrorCode::PhoneInvalid,
        ),
    ] {
        let mut client = RawClient::connect(addr).await;
        let error = request(&mut client, "RegisterRequest", payload)
            .await
            .expect_err(label);
        assert_eq!(error.code, expected, "{label}");
    }

    // 所有非法请求都未创建账号，修正后仍可注册该手机号。
    let mut client = RawClient::connect(addr).await;
    request(
        &mut client,
        "RegisterRequest",
        json!({
            "phone": "13800000020",
            "password": "Test12345",
            "displayName": "合法名",
        }),
    )
    .await
    .expect_ok("修正后注册");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn legacy_sms_code_auth_is_rejected() {
    let addr = common::start_server().await;
    let mut client = RawClient::connect(addr).await;
    let error = request(
        &mut client,
        "AuthRequest",
        json!({ "phone": "13800000030", "code": "123456" }),
    )
    .await
    .expect_err("旧验证码载荷");
    assert_eq!(error.code, ErrorCode::BadPayload);
}
