//! 管理服务端卡牌/技能接口调用；与训练接口共用地址和 Bearer token。

use std::sync::OnceLock;
use std::time::Duration;

use reqwest::header::{AUTHORIZATION, HeaderValue};
use serde_json::Value;

/// 卡牌索引筛选条件。
#[derive(Clone, Copy, Default)]
pub struct CardFilters {
    pub card_type: Option<&'static str>,
    pub scientist: Option<bool>,
    pub in_shop_pool: Option<bool>,
}

fn client() -> &'static reqwest::blocking::Client {
    static CLIENT: OnceLock<reqwest::blocking::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(20))
            .build()
            .unwrap_or_else(|_| reqwest::blocking::Client::new())
    })
}

fn endpoint(base: &str, path: &str) -> Result<reqwest::Url, String> {
    reqwest::Url::parse(&format!("{base}{path}")).map_err(|error| format!("地址无效：{error}"))
}

fn authorized(url: reqwest::Url, token: &str) -> Result<reqwest::blocking::RequestBuilder, String> {
    let value = HeaderValue::from_str(&format!("Bearer {token}"))
        .map_err(|error| format!("令牌无效：{error}"))?;
    Ok(client().get(url).header(AUTHORIZATION, value))
}

fn get_json(url: reqwest::Url, token: &str) -> Result<Value, String> {
    let response = authorized(url.clone(), token)?
        .send()
        .map_err(|error| format!("请求 {url} 失败：{error}"))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("{url} 返回 HTTP {status}"));
    }
    response
        .json()
        .map_err(|error| format!("响应解析失败：{error}"))
}

/// `GET /api/cards`：按筛选条件返回卡牌索引。
pub fn fetch_cards(
    base: &str,
    token: &str,
    query: &str,
    filters: CardFilters,
) -> Result<Value, String> {
    let mut url = endpoint(base, "/api/cards")?;
    {
        let mut pairs = url.query_pairs_mut();
        if !query.trim().is_empty() {
            pairs.append_pair("q", query.trim());
        }
        if let Some(card_type) = filters.card_type {
            pairs.append_pair("card_type", card_type);
        }
        if let Some(scientist) = filters.scientist {
            pairs.append_pair("scientist", if scientist { "true" } else { "false" });
        }
        if let Some(in_shop_pool) = filters.in_shop_pool {
            pairs.append_pair("in_shop_pool", if in_shop_pool { "true" } else { "false" });
        }
    }
    get_json(url, token)
}

/// `GET /api/cards/{id}`：卡牌详情。
pub fn fetch_card(base: &str, token: &str, id: &str) -> Result<Value, String> {
    let url = endpoint(base, &format!("/api/cards/{id}"))?;
    get_json(url, token)
}

/// `GET /api/skills`：按搜索词返回技能索引。
pub fn fetch_skills(base: &str, token: &str, query: &str) -> Result<Value, String> {
    let mut url = endpoint(base, "/api/skills")?;
    if !query.trim().is_empty() {
        url.query_pairs_mut().append_pair("q", query.trim());
    }
    get_json(url, token)
}

/// `GET /api/skills/{id}`：技能详情。
pub fn fetch_skill(base: &str, token: &str, id: &str) -> Result<Value, String> {
    let url = endpoint(base, &format!("/api/skills/{id}"))?;
    get_json(url, token)
}

/// 拉取单卡卡面；`404` 表示该卡没有卡面，其他错误照常返回。
pub fn fetch_face(base: &str, token: &str, id: &str) -> Result<Option<Vec<u8>>, String> {
    let url = endpoint(base, &format!("/api/cards/{id}/face"))?;
    let response = authorized(url, token)?
        .send()
        .map_err(|error| format!("卡面请求失败：{error}"))?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !response.status().is_success() {
        return Err(format!("卡面返回 HTTP {}", response.status()));
    }
    response
        .bytes()
        .map(|bytes| Some(bytes.to_vec()))
        .map_err(|error| format!("卡面读取失败：{error}"))
}

/// 解码 PNG 为 RGBA8；失败返回 `None`。
pub fn decode_png(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let image = image::load_from_memory_with_format(bytes, image::ImageFormat::Png).ok()?;
    let rgba = image.to_rgba8();
    let (width, height) = rgba.dimensions();
    Some((width, height, rgba.into_raw()))
}

/// 详情接口的 `card` 段；缺失时退化为整个响应。
pub fn detail_card(detail: &Value) -> &Value {
    detail.get("card").unwrap_or(detail)
}

/// 读取字符串字段，缺失时返回空串。
pub fn text_field(value: &Value, key: &str) -> String {
    match value.get(key) {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::Bool(flag)) => flag.to_string(),
        _ => String::new(),
    }
}

/// 读取数值/字符串字段并转成展示文本；缺失或 null 返回破折号。
pub fn display_field(value: &Value, key: &str) -> String {
    match value.get(key) {
        Some(Value::Null) | None => "—".to_string(),
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::Bool(true)) => "是".to_string(),
        Some(Value::Bool(false)) => "否".to_string(),
        Some(other) => serde_json::to_string(other).unwrap_or_else(|_| "—".to_string()),
    }
}

/// 分类值数组转展示文本。
pub fn play_text(value: &Value) -> String {
    value
        .get("play")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(", ")
        })
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| "—".to_string())
}

pub fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_else(|_| "{}".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn field_text_renders_nulls_and_numbers() {
        let card = json!({
            "name": "亚当·斯密",
            "display_cost": 3,
            "attack": null,
            "scientist": true,
            "play": ["mammal", "machine"]
        });
        assert_eq!(display_field(&card, "display_cost"), "3");
        assert_eq!(display_field(&card, "attack"), "—");
        assert_eq!(display_field(&card, "scientist"), "是");
        assert_eq!(play_text(&card), "mammal, machine");
        assert_eq!(text_field(&card, "name"), "亚当·斯密");
    }
}
