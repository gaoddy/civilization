//! 服务端内容拉取与卡牌字段读取。

use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::Duration;

use serde_json::Value;

/// 未填写地址时连接的本地服务端。
pub const DEFAULT_URL: &str = "http://127.0.0.1:8080";

/// `GET /content` 的结果。
pub struct Content {
    pub version: String,
    pub cards: Vec<Value>,
    pub skills: HashMap<String, Value>,
}

/// 补全协议并去掉末尾斜杠；空串回落到 [`DEFAULT_URL`]。
pub fn normalize_base(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        DEFAULT_URL.to_string()
    } else if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("http://{trimmed}")
    }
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

/// 拉取 `{base}/content`；服务端返回非 2xx 或结构不符时给出可读错误。
pub fn fetch_content(base: &str) -> Result<Content, String> {
    let url = format!("{base}/content");
    let response = client()
        .get(&url)
        .send()
        .map_err(|error| format!("连接 {url} 失败：{error}"))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("{url} 返回 HTTP {status}"));
    }
    let value: Value = response
        .json()
        .map_err(|error| format!("内容解析失败：{error}"))?;
    let version = value
        .get("version")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let cards = value
        .get("cards")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if cards.is_empty() {
        return Err("内容中没有卡牌".to_string());
    }
    let skills = value
        .get("skills")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|skill| {
                    skill
                        .get("id")
                        .and_then(Value::as_str)
                        .map(|id| (id.to_string(), skill.clone()))
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(Content {
        version,
        cards,
        skills,
    })
}

/// 拉取单卡卡面；`404` 表示该卡没有卡面，其他错误照常返回。
pub fn fetch_face(base: &str, id: &str) -> Result<Option<Vec<u8>>, String> {
    let url = format!("{base}/cards/{id}/face");
    let response = client()
        .get(&url)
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

/// 解码 PNG 为 RGBA8；失败返回 `None`，界面按无卡面处理。
pub fn decode_png(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let image = image::load_from_memory_with_format(bytes, image::ImageFormat::Png).ok()?;
    let rgba = image.to_rgba8();
    let (width, height) = rgba.dimensions();
    Some((width, height, rgba.into_raw()))
}

pub fn card_id(card: &Value) -> &str {
    card.get("id").and_then(Value::as_str).unwrap_or_default()
}

fn field_text(value: &Value) -> String {
    match value {
        Value::Null => "—".to_string(),
        Value::String(text) => text.clone(),
        Value::Bool(true) => "是".to_string(),
        Value::Bool(false) => "否".to_string(),
        Value::Number(number) => number.to_string(),
        other => serde_json::to_string(other).unwrap_or_else(|_| "—".to_string()),
    }
}

fn get_text(card: &Value, key: &str) -> String {
    card.get(key).map_or_else(|| "—".to_string(), field_text)
}

/// 列表行的第二行：类型与基础数值。
pub fn row_label(card: &Value) -> String {
    let mut parts = Vec::new();
    for key in ["card_type", "era"] {
        if let Some(text) = card.get(key).and_then(Value::as_str) {
            parts.push(text.to_string());
        }
    }
    let cost = card
        .get("display_cost")
        .or_else(|| card.get("cost"))
        .and_then(Value::as_i64);
    if let Some(cost) = cost {
        parts.push(format!("费{cost}"));
    }
    if let Some(attack) = card.get("attack").and_then(Value::as_i64) {
        parts.push(format!("攻{attack}"));
    }
    if let Some(health) = card.get("health").and_then(Value::as_i64) {
        parts.push(format!("血{health}"));
    }
    parts.join(" · ")
}

/// 搜索匹配 id、类型、时代、子类型与分类。
pub fn matches_query(card: &Value, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return true;
    }
    let mut haystack = String::new();
    for key in ["id", "card_type", "era", "subtype", "taxon"] {
        if let Some(text) = card.get(key).and_then(Value::as_str) {
            haystack.push_str(text);
            haystack.push(' ');
        }
    }
    if let Some(categories) = card.get("categories").and_then(Value::as_array) {
        for category in categories {
            if let Some(text) = category.get("value").and_then(Value::as_str) {
                haystack.push_str(text);
                haystack.push(' ');
            }
        }
    }
    haystack.to_lowercase().contains(&query)
}

/// 详情字段表。
pub fn detail_lines(card: &Value) -> Vec<(String, String)> {
    let categories = card
        .get("categories")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let kind = item.get("kind").and_then(Value::as_str)?;
                    let value = item.get("value").and_then(Value::as_str)?;
                    Some(format!("{kind}:{value}"))
                })
                .collect::<Vec<_>>()
                .join(", ")
        })
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| "—".to_string());
    vec![
        ("id".to_string(), get_text(card, "id")),
        ("类型".to_string(), get_text(card, "card_type")),
        ("时代".to_string(), get_text(card, "era")),
        ("等级".to_string(), get_text(card, "level")),
        ("费用".to_string(), get_text(card, "display_cost")),
        ("攻击".to_string(), get_text(card, "attack")),
        ("生命".to_string(), get_text(card, "health")),
        ("子类型".to_string(), get_text(card, "subtype")),
        ("分类单元".to_string(), get_text(card, "taxon")),
        ("科学家".to_string(), get_text(card, "scientist")),
        ("商店池".to_string(), get_text(card, "in_shop_pool")),
        ("光环核心".to_string(), get_text(card, "aura_core")),
        ("分类".to_string(), categories),
    ]
}

/// 卡牌引用的技能；未找到定义时保留 id 并标注缺失。
pub fn skill_lines(card: &Value, skills: &HashMap<String, Value>) -> Vec<(String, String)> {
    let mut lines = Vec::new();
    let Some(ids) = card.get("skills").and_then(Value::as_array) else {
        return lines;
    };
    for id in ids.iter().filter_map(Value::as_str) {
        match skills.get(id) {
            Some(skill) => {
                let pretty = serde_json::to_string_pretty(skill).unwrap_or_else(|_| id.to_string());
                lines.push((id.to_string(), pretty));
            }
            None => lines.push((id.to_string(), "未找到技能定义".to_string())),
        }
    }
    lines
}

pub fn raw_json(card: &Value) -> String {
    serde_json::to_string_pretty(card).unwrap_or_else(|_| "{}".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn base_url_gets_a_scheme_and_no_trailing_slash() {
        assert_eq!(normalize_base(""), DEFAULT_URL);
        assert_eq!(normalize_base("  "), DEFAULT_URL);
        assert_eq!(normalize_base("127.0.0.1:8080/"), "http://127.0.0.1:8080");
        assert_eq!(
            normalize_base("https://example.com/"),
            "https://example.com"
        );
    }

    #[test]
    fn search_matches_id_type_and_era() {
        let card = json!({
            "id": "louis-pasteur",
            "card_type": "minion",
            "era": "industrial",
            "subtype": "microbiology",
            "categories": [{"kind": "play", "value": "bacteria"}]
        });
        assert!(matches_query(&card, ""));
        assert!(matches_query(&card, "pasteur"));
        assert!(matches_query(&card, "BACTERIA"));
        assert!(matches_query(&card, "industrial"));
        assert!(!matches_query(&card, "medieval"));
    }

    /// 需要本地服务端：先 `make server-run`，再
    /// `cargo test -- --ignored live_server_content_and_face`。
    #[test]
    #[ignore = "需要本地服务端"]
    fn live_server_content_and_face() {
        let base = "http://127.0.0.1:8080";
        let content = fetch_content(base).expect("应能拉取 /content");
        assert!(content.cards.len() > 100);
        assert!(!content.version.is_empty());

        let bytes = fetch_face(base, "adam-smith")
            .expect("卡面请求应成功")
            .expect("adam-smith 应有卡面");
        let (width, height, rgba) = decode_png(&bytes).expect("卡面应是可解码 PNG");
        assert!(width > 0 && height > 0);
        assert_eq!(rgba.len(), (width * height * 4) as usize);
    }

    #[test]
    fn detail_lines_render_nulls_and_categories() {
        let card = json!({
            "id": "adam-smith",
            "card_type": "minion",
            "cost": null,
            "categories": [{"kind": "play", "value": "economics"}],
            "skills": ["wealth-of-nations"]
        });
        let lines = detail_lines(&card);
        assert!(lines.contains(&("费用".to_string(), "—".to_string())));
        assert!(lines.contains(&("分类".to_string(), "play:economics".to_string())));

        let mut skills = HashMap::new();
        skills.insert(
            "wealth-of-nations".to_string(),
            json!({"id": "wealth-of-nations", "keyword": "battlecry"}),
        );
        let skill_lines = skill_lines(&card, &skills);
        assert_eq!(skill_lines.len(), 1);
        assert!(skill_lines[0].1.contains("battlecry"));
    }
}
