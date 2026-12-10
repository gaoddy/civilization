//! 玩家建议 HTTP 端到端：鉴权、分类/对象校验、筛选与游标分页。
//!
//! 未配置数据库时服务退化为进程内存储，本文件覆盖该路径。

mod common;

use common::{RawClient, authenticate, start_server};
use reqwest::StatusCode;
use serde_json::{Value, json};

fn endpoint(addr: std::net::SocketAddr) -> String {
    format!("http://{addr}/api/v1/suggestions")
}

async fn json_body(response: reqwest::Response) -> Value {
    response.json().await.expect("响应应为 JSON")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn suggestion_http_requires_bearer_and_reads_back_without_auth() {
    let addr = start_server().await;
    let url = endpoint(addr);
    let mut ws = RawClient::connect(addr).await;
    let (_, token) = authenticate(&mut ws, "suggestion-writer").await;
    let http = reqwest::Client::new();

    let missing_auth = http
        .post(&url)
        .json(&json!({
            "category": "card",
            "targetId": "adam-smith",
            "content": "希望亚当·斯密多一个成长效果",
        }))
        .send()
        .await
        .expect("请求应成功");
    assert_eq!(missing_auth.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(json_body(missing_auth).await["code"], "AUTH_FAILED");

    let created = http
        .post(&url)
        .bearer_auth(&token)
        .json(&json!({
            "category": "card",
            "targetId": "adam-smith",
            "content": "希望亚当·斯密多一个成长效果",
        }))
        .send()
        .await
        .expect("请求应成功");
    assert_eq!(created.status(), StatusCode::CREATED);
    let created_body = json_body(created).await;
    let suggestion_id = created_body["suggestionId"]
        .as_str()
        .expect("应返回建议 id")
        .to_string();
    assert!(suggestion_id.starts_with("s_"));
    assert!(created_body["createdAt"].is_string(), "应返回创建时间");

    let mechanic = http
        .post(&url)
        .bearer_auth(&token)
        .json(&json!({
            "category": "mechanic",
            "content": "希望战斗阶段可以手动加速",
        }))
        .send()
        .await
        .expect("请求应成功");
    assert_eq!(mechanic.status(), StatusCode::CREATED);

    let listed = http
        .get(&url)
        .query(&[("category", "card"), ("status", "pending")])
        .send()
        .await
        .expect("请求应成功");
    assert_eq!(listed.status(), StatusCode::OK);
    let listed_body = json_body(listed).await;
    let items = listed_body["items"].as_array().expect("应返回列表");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["suggestionId"], suggestion_id);
    assert_eq!(items[0]["category"], "card");
    assert_eq!(items[0]["targetId"], "adam-smith");
    assert_eq!(items[0]["status"], "pending");
    assert!(items[0].get("accountId").is_none(), "读接口不得暴露账号 id");
    assert!(
        items[0].get("implementationNote").is_none(),
        "未实现的建议不返回实现描述"
    );

    let accepted = http
        .get(&url)
        .query(&[("status", "accepted")])
        .send()
        .await
        .expect("请求应成功");
    let accepted_body = json_body(accepted).await;
    assert!(
        accepted_body["items"]
            .as_array()
            .expect("应返回列表")
            .is_empty(),
        "状态筛选应生效"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn suggestion_http_rejects_invalid_target_and_content() {
    let addr = start_server().await;
    let url = endpoint(addr);
    let mut ws = RawClient::connect(addr).await;
    let (_, token) = authenticate(&mut ws, "suggestion-invalid").await;
    let http = reqwest::Client::new();

    for body in [
        json!({ "category": "card", "content": "缺少对象" }),
        json!({ "category": "card", "targetId": "not-a-card", "content": "对象不存在" }),
        json!({ "category": "hero", "targetId": "division-of-labor", "content": "对象不属于英雄" }),
        json!({ "category": "skill", "targetId": "adam-smith", "content": "对象不属于技能" }),
        json!({ "category": "mechanic", "targetId": "adam-smith", "content": "机制不应带对象" }),
        json!({ "category": "other", "targetId": "adam-smith", "content": "其他不应带对象" }),
    ] {
        let response = http
            .post(&url)
            .bearer_auth(&token)
            .json(&body)
            .send()
            .await
            .expect("请求应成功");
        assert_eq!(
            response.status(),
            StatusCode::UNPROCESSABLE_ENTITY,
            "非法对象应返回 422：{body}"
        );
        assert_eq!(
            json_body(response).await["code"],
            "SUGGESTION_TARGET_INVALID"
        );
    }

    let empty = http
        .post(&url)
        .bearer_auth(&token)
        .json(&json!({ "category": "mechanic", "content": "   " }))
        .send()
        .await
        .expect("请求应成功");
    assert_eq!(empty.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json_body(empty).await["code"], "SUGGESTION_CONTENT_INVALID");

    let too_long = "字".repeat(1001);
    let too_long_response = http
        .post(&url)
        .bearer_auth(&token)
        .json(&json!({ "category": "mechanic", "content": too_long }))
        .send()
        .await
        .expect("请求应成功");
    assert_eq!(too_long_response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        json_body(too_long_response).await["code"],
        "SUGGESTION_CONTENT_INVALID"
    );

    let unknown_category = http
        .post(&url)
        .bearer_auth(&token)
        .json(&json!({ "category": "unknown", "content": "未知分类" }))
        .send()
        .await
        .expect("请求应成功");
    assert_eq!(unknown_category.status(), StatusCode::BAD_REQUEST);

    let invalid_filter = http
        .get(&url)
        .query(&[("status", "unknown")])
        .send()
        .await
        .expect("请求应成功");
    assert_eq!(invalid_filter.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        json_body(invalid_filter).await["code"],
        "SUGGESTION_FILTER_INVALID"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn suggestion_http_paginates_with_cursor() {
    let addr = start_server().await;
    let url = endpoint(addr);
    let mut ws = RawClient::connect(addr).await;
    let (_, token) = authenticate(&mut ws, "suggestion-page").await;
    let http = reqwest::Client::new();

    for index in 0..3 {
        let response = http
            .post(&url)
            .bearer_auth(&token)
            .json(&json!({
                "category": "mechanic",
                "content": format!("第 {index} 条建议"),
            }))
            .send()
            .await
            .expect("请求应成功");
        assert_eq!(response.status(), StatusCode::CREATED);
    }

    let first = http
        .get(&url)
        .query(&[("limit", "2")])
        .send()
        .await
        .expect("请求应成功");
    let first_body = json_body(first).await;
    assert_eq!(first_body["items"].as_array().expect("应返回列表").len(), 2);
    let cursor = first_body["nextCursor"]
        .as_str()
        .expect("满页应返回游标")
        .to_string();

    let second = http
        .get(&url)
        .query(&[("limit", "2"), ("cursor", cursor.as_str())])
        .send()
        .await
        .expect("请求应成功");
    let second_body = json_body(second).await;
    assert_eq!(
        second_body["items"].as_array().expect("应返回列表").len(),
        1
    );
    assert!(second_body.get("nextCursor").is_none(), "末页不应返回游标");

    let missing = http
        .get(&url)
        .query(&[("cursor", "s_missing")])
        .send()
        .await
        .expect("请求应成功");
    assert_eq!(missing.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        json_body(missing).await["code"],
        "SUGGESTION_FILTER_INVALID"
    );
}
