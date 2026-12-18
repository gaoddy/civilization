//! 展示名改名的服务端联动：好友与同桌玩家立即看到新名字。
//!
//! 改名本身落库与冷却由 `account` 单元测试覆盖；这里只驱动真实 WebSocket，
//! 断言 `SetDisplayName` 成功后各存储与广播链路一致。

mod common;

use std::time::Duration;

use common::{RawClient, start_server, wait_room_update, wait_room_update_until};
use protocol::{FriendUpdate, ServerMessage};
use serde_json::json;

/// 手机号 + 密码注册并登录，返回 `(player_id, player_code)`。
async fn login(client: &mut RawClient, name: &str) -> (String, String) {
    client
        .send(
            "RegisterRequest",
            json!({
                "phone": common::phone_for(name),
                "password": common::TEST_PASSWORD,
                "displayName": name,
            }),
        )
        .await;
    loop {
        if let Some((_, message)) = client.recv().await {
            match message {
                ServerMessage::AuthResult(result) => {
                    return (result.player_id, result.player_code);
                }
                ServerMessage::Error(error) => {
                    panic!("注册失败: {} {}", error.code, error.message);
                }
                _ => {}
            }
        }
    }
}

async fn wait_friend_update(
    client: &mut RawClient,
    predicate: impl Fn(&FriendUpdate) -> bool,
) -> FriendUpdate {
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let (_, message) = client.recv().await.expect("等待好友更新时连接关闭");
            if let ServerMessage::FriendUpdate(update) = message
                && predicate(&update)
            {
                return update;
            }
        }
    })
    .await
    .expect("10 秒内应收到满足条件的好友更新")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn friend_sees_renamed_display_name() {
    let addr = start_server().await;

    let mut host = RawClient::connect(addr).await;
    let (host_id, _) = login(&mut host, "host-a").await;
    let mut guest = RawClient::connect(addr).await;
    let (_, guest_code) = login(&mut guest, "guest-a").await;

    host.send("FriendRequest", json!({ "toPlayerCode": guest_code }))
        .await;
    wait_friend_update(&mut guest, |update| {
        update
            .incoming
            .iter()
            .any(|entry| entry.player_id == host_id)
    })
    .await;
    guest
        .send(
            "FriendRespond",
            json!({ "fromPlayerId": host_id, "accept": true }),
        )
        .await;
    wait_friend_update(&mut host, |update| !update.friends.is_empty()).await;
    wait_friend_update(&mut guest, |update| !update.friends.is_empty()).await;

    host.send("SetDisplayName", json!({ "displayName": "新名字" }))
        .await;

    let update = wait_friend_update(&mut guest, |update| {
        update
            .friends
            .iter()
            .any(|entry| entry.player_id == host_id && entry.display_name == "新名字")
    })
    .await;
    assert_eq!(update.friends[0].player_id, host_id);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn room_sees_renamed_display_name() {
    let addr = start_server().await;

    let mut host = RawClient::connect(addr).await;
    let (host_id, _) = login(&mut host, "room-host").await;
    host.send("CreateRoom", json!({})).await;
    let room = wait_room_update(&mut host).await;

    let mut guest = RawClient::connect(addr).await;
    let (guest_id, _) = login(&mut guest, "room-guest").await;
    guest.send("JoinRoom", json!({ "code": room.code })).await;
    // 加入房间只给新玩家回一份快照；房主在下一次房间广播时才会收到两人座位。
    let joined = wait_room_update_until(&mut guest, |update| update.players.len() == 2).await;
    assert!(
        joined
            .players
            .iter()
            .any(|player| player.player_id == host_id),
        "加入快照应包含房主"
    );

    host.send("SetDisplayName", json!({ "displayName": "房主改名" }))
        .await;

    // 房主与同桌玩家都收到广播，座位行换成新名字。
    let renamed = wait_room_update_until(&mut host, |update| {
        update
            .players
            .iter()
            .any(|player| player.player_id == host_id && player.display_name == "房主改名")
    })
    .await;
    assert_eq!(renamed.players.len(), 2);

    let seen = wait_room_update_until(&mut guest, |update| {
        update
            .players
            .iter()
            .any(|player| player.player_id == guest_id)
            && update
                .players
                .iter()
                .any(|player| player.player_id == host_id && player.display_name == "房主改名")
    })
    .await;
    assert_eq!(seen.players.len(), 2);
}
