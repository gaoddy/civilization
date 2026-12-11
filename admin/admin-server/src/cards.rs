//! 管理平台卡牌/技能接口：索引与详情。
//!
//! 数据来自内嵌的 `cards.json`、`skills.json`、`client-text.json` 与
//! `client-content.json`（只取内容版本）；只读、无数据库。索引不分页，按参数过滤后整体返回。

use std::collections::HashMap;
use std::sync::OnceLock;

use axum::Json;
use axum::extract::{Path, Query};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::{Map, Value, json};

const CARDS_JSON: &str = include_str!("../../../server/data/current/cards.json");
const SKILLS_JSON: &str = include_str!("../../../server/data/current/skills.json");
const TEXT_JSON: &str = include_str!("../../../server/data/current/client-text.json");
const CONTENT_JSON: &str = include_str!("../../../server/data/current/client-content.json");

const MINION_DISPLAY_COST: u8 = 3;
const NO_CACHE: HeaderValue = HeaderValue::from_static("no-cache");

struct DevData {
    cards: Vec<Value>,
    card_pos: HashMap<String, usize>,
    skills: Vec<Value>,
    skill_pos: HashMap<String, usize>,
    /// 技能 id → 引用它的卡牌 id，按卡牌 id 排序。
    skill_cards: HashMap<String, Vec<String>>,
    texts: HashMap<String, HashMap<String, String>>,
    default_locale: String,
}

impl DevData {
    fn load() -> Result<Self, String> {
        let mut cards: Vec<Value> =
            serde_json::from_str(CARDS_JSON).map_err(|err| format!("cards.json: {err}"))?;
        cards.sort_by(|left, right| value_str(left, "id").cmp(value_str(right, "id")));
        let mut skills: Vec<Value> =
            serde_json::from_str(SKILLS_JSON).map_err(|err| format!("skills.json: {err}"))?;
        skills.sort_by(|left, right| value_str(left, "id").cmp(value_str(right, "id")));

        let text: Value =
            serde_json::from_str(TEXT_JSON).map_err(|err| format!("client-text.json: {err}"))?;
        let default_locale = text
            .get("default_locale")
            .and_then(Value::as_str)
            .unwrap_or("zh-Hans")
            .to_string();
        let texts = text
            .get("locales")
            .and_then(Value::as_object)
            .map(|locales| {
                locales
                    .iter()
                    .filter_map(|(locale, entries)| {
                        let entries = entries.as_object()?;
                        Some((
                            locale.clone(),
                            entries
                                .iter()
                                .filter_map(|(key, value)| {
                                    value.as_str().map(|value| (key.clone(), value.to_string()))
                                })
                                .collect::<HashMap<_, _>>(),
                        ))
                    })
                    .collect::<HashMap<_, _>>()
            })
            .unwrap_or_default();

        let mut skill_cards: HashMap<String, Vec<String>> = HashMap::new();
        for card in &cards {
            let Some(ids) = card.get("skills").and_then(Value::as_array) else {
                continue;
            };
            for id in ids.iter().filter_map(Value::as_str) {
                skill_cards
                    .entry(id.to_string())
                    .or_default()
                    .push(value_str(card, "id").to_string());
            }
        }

        let card_pos = cards
            .iter()
            .enumerate()
            .map(|(index, card)| (value_str(card, "id").to_string(), index))
            .collect();
        let skill_pos = skills
            .iter()
            .enumerate()
            .map(|(index, skill)| (value_str(skill, "id").to_string(), index))
            .collect();

        Ok(Self {
            cards,
            card_pos,
            skills,
            skill_pos,
            skill_cards,
            texts,
            default_locale,
        })
    }

    fn locale<'a>(&'a self, requested: Option<&'a str>) -> &'a str {
        requested
            .filter(|locale| {
                self.texts
                    .get(*locale)
                    .is_some_and(|entries| !entries.is_empty())
            })
            .unwrap_or(&self.default_locale)
    }

    fn text(&self, locale: &str, key: &str) -> Option<&str> {
        self.texts
            .get(locale)
            .and_then(|entries| entries.get(key))
            .or_else(|| {
                self.texts
                    .get(&self.default_locale)
                    .and_then(|entries| entries.get(key))
            })
            .map(String::as_str)
    }

    fn card_name(&self, locale: &str, id: &str) -> String {
        self.text(locale, &format!("card.{id}.name"))
            .map_or_else(|| id.to_string(), str::to_string)
    }

    fn skill_name(&self, locale: &str, id: &str) -> String {
        self.text(locale, &format!("skill.{id}.name"))
            .map_or_else(|| id.to_string(), str::to_string)
    }

    fn card(&self, id: &str) -> Option<&Value> {
        self.card_pos.get(id).map(|&index| &self.cards[index])
    }

    fn skill(&self, id: &str) -> Option<&Value> {
        self.skill_pos.get(id).map(|&index| &self.skills[index])
    }

    /// 内嵌数据损坏时的空集：接口返回空列表，而不是让服务端崩溃。
    fn empty() -> Self {
        Self {
            cards: Vec::new(),
            card_pos: HashMap::new(),
            skills: Vec::new(),
            skill_pos: HashMap::new(),
            skill_cards: HashMap::new(),
            texts: HashMap::new(),
            default_locale: "zh-Hans".to_string(),
        }
    }
}

fn data() -> &'static DevData {
    static DATA: OnceLock<DevData> = OnceLock::new();
    DATA.get_or_init(|| DevData::load().unwrap_or_else(|_| DevData::empty()))
}

/// 内容版本：`client-content.json` 的 `version` 字段，与客户端 `/content` 一致。
fn version() -> &'static str {
    static VERSION: OnceLock<String> = OnceLock::new();
    VERSION.get_or_init(|| {
        serde_json::from_str::<Value>(CONTENT_JSON)
            .ok()
            .and_then(|value| {
                value
                    .get("version")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
            .unwrap_or_default()
    })
}

fn value_str<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn field_text(value: &Value, key: &str) -> String {
    match value.get(key) {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::Bool(flag)) => flag.to_string(),
        _ => String::new(),
    }
}

fn parse_bool(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" => Some(true),
        "false" | "0" | "no" => Some(false),
        _ => None,
    }
}

fn display_cost(card: &Value) -> Value {
    if value_str(card, "card_type") == "minion" {
        Value::from(MINION_DISPLAY_COST)
    } else {
        card.get("cost").cloned().unwrap_or(Value::Null)
    }
}

fn play_values(card: &Value) -> Vec<String> {
    card.get("categories")
        .and_then(Value::as_array)
        .map(|categories| {
            categories
                .iter()
                .filter(|category| value_str(category, "kind") == "play")
                .filter_map(|category| category.get("value").and_then(Value::as_str))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// 卡牌索引摘要：只含列表需要的字段。
fn card_summary(card: &Value, data: &DevData, locale: &str) -> Value {
    let id = value_str(card, "id");
    json!({
        "id": id,
        "name": data.card_name(locale, id),
        "card_type": card.get("card_type").cloned().unwrap_or(Value::Null),
        "era": card.get("era").cloned().unwrap_or(Value::Null),
        "level": card.get("level").cloned().unwrap_or(Value::Null),
        "display_cost": display_cost(card),
        "attack": card.get("attack").cloned().unwrap_or(Value::Null),
        "health": card.get("health").cloned().unwrap_or(Value::Null),
        "scientist": card.get("scientist").cloned().unwrap_or(Value::Null),
        "in_shop_pool": card.get("in_shop_pool").cloned().unwrap_or(Value::Null),
        "subtype": card.get("subtype").cloned().unwrap_or(Value::Null),
        "taxon": card.get("taxon").cloned().unwrap_or(Value::Null),
        "play": play_values(card),
    })
}

fn matches_card(
    card: &Value,
    params: &HashMap<String, String>,
    data: &DevData,
    locale: &str,
) -> bool {
    if let Some(query) = params
        .get("q")
        .map(|query| query.trim().to_lowercase())
        .filter(|query| !query.is_empty())
    {
        let id = value_str(card, "id");
        let haystack = format!("{id} {}", data.card_name(locale, id)).to_lowercase();
        if !haystack.contains(&query) {
            return false;
        }
    }
    for key in ["card_type", "era", "subtype", "taxon", "level"] {
        if let Some(expected) = params.get(key)
            && field_text(card, key) != *expected
        {
            return false;
        }
    }
    for key in ["scientist", "in_shop_pool"] {
        if let Some(expected) = params.get(key).and_then(|raw| parse_bool(raw))
            && card.get(key).and_then(Value::as_bool) != Some(expected)
        {
            return false;
        }
    }
    if let Some(play) = params.get("play")
        && !play_values(card).iter().any(|value| value == play)
    {
        return false;
    }
    true
}

fn skill_summary(skill: &Value, data: &DevData, locale: &str) -> Value {
    let id = value_str(skill, "id");
    json!({
        "id": id,
        "name": data.skill_name(locale, id),
        "keyword": skill.get("keyword").cloned().unwrap_or(Value::Null),
        "cost": skill.get("cost").cloned().unwrap_or(Value::Null),
        "uses_per_turn": skill.get("uses_per_turn").cloned().unwrap_or(Value::Null),
    })
}

fn matches_skill(
    skill: &Value,
    params: &HashMap<String, String>,
    data: &DevData,
    locale: &str,
) -> bool {
    if let Some(query) = params
        .get("q")
        .map(|query| query.trim().to_lowercase())
        .filter(|query| !query.is_empty())
    {
        let id = value_str(skill, "id");
        let name = data.skill_name(locale, id);
        let text = data
            .text(locale, &format!("skill.{id}.text"))
            .unwrap_or_default();
        let haystack = format!("{id} {name} {text}").to_lowercase();
        if !haystack.contains(&query) {
            return false;
        }
    }
    for key in ["keyword", "cost"] {
        if let Some(expected) = params.get(key)
            && field_text(skill, key) != *expected
        {
            return false;
        }
    }
    true
}

fn with_skill_text(skill: &Value, data: &DevData, locale: &str) -> Value {
    let id = value_str(skill, "id").to_string();
    let mut skill = skill.clone();
    if let Some(object) = skill.as_object_mut() {
        object.insert(
            "name".to_string(),
            Value::String(data.skill_name(locale, &id)),
        );
        object.insert(
            "text".to_string(),
            Value::String(
                data.text(locale, &format!("skill.{id}.text"))
                    .unwrap_or_default()
                    .to_string(),
            ),
        );
        if let Some(golden) = data.text(locale, &format!("skill.{id}.text.golden")) {
            object.insert("text_golden".to_string(), Value::String(golden.to_string()));
        }
    }
    skill
}

fn json_response(value: Value) -> Response {
    let mut response = Json(value).into_response();
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, NO_CACHE);
    response
}

fn not_found() -> Response {
    (StatusCode::NOT_FOUND, Json(json!({"error": "not_found"}))).into_response()
}

/// `GET /cards`：卡牌索引，支持 `q`、`card_type`、`era`、`subtype`、`taxon`、
/// `level`、`scientist`、`in_shop_pool` 与 `play` 过滤。
pub async fn cards(Query(params): Query<HashMap<String, String>>) -> Response {
    let data = data();
    let locale = data.locale(params.get("locale").map(String::as_str));
    let items: Vec<Value> = data
        .cards
        .iter()
        .filter(|card| matches_card(card, &params, data, locale))
        .map(|card| card_summary(card, data, locale))
        .collect();
    json_response(json!({
        "version": version(),
        "locale": locale,
        "items": items,
    }))
}

/// `GET /cards/{id}`：卡牌详情，包含翻译文本与完整技能。
pub async fn card(
    Path(id): Path<String>,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let data = data();
    let Some(source) = data.card(&id) else {
        return not_found();
    };
    let locale = data.locale(params.get("locale").map(String::as_str));
    let mut card = source.clone();
    if let Some(object) = card.as_object_mut() {
        insert_card_text(object, &id, data, locale);
        object.insert("display_cost".to_string(), display_cost(source));
    }
    let skills: Vec<Value> = source
        .get("skills")
        .and_then(Value::as_array)
        .map(|ids| {
            ids.iter()
                .filter_map(Value::as_str)
                .filter_map(|id| data.skill(id))
                .map(|skill| with_skill_text(skill, data, locale))
                .collect()
        })
        .unwrap_or_default();
    json_response(json!({
        "version": version(),
        "locale": locale,
        "card": card,
        "skills": skills,
    }))
}

fn insert_card_text(object: &mut Map<String, Value>, id: &str, data: &DevData, locale: &str) {
    object.insert(
        "name".to_string(),
        Value::String(data.card_name(locale, id)),
    );
    if let Some(introduction) = data.text(locale, &format!("card.{id}.introduction")) {
        object.insert(
            "introduction".to_string(),
            Value::String(introduction.to_string()),
        );
    }
}

/// `GET /skills`：技能索引，支持 `q`、`keyword` 与 `cost` 过滤。
pub async fn skills(Query(params): Query<HashMap<String, String>>) -> Response {
    let data = data();
    let locale = data.locale(params.get("locale").map(String::as_str));
    let items: Vec<Value> = data
        .skills
        .iter()
        .filter(|skill| matches_skill(skill, &params, data, locale))
        .map(|skill| skill_summary(skill, data, locale))
        .collect();
    json_response(json!({
        "version": version(),
        "locale": locale,
        "items": items,
    }))
}

/// `GET /skills/{id}`：技能详情，包含翻译文本与引用它的卡牌。
pub async fn skill(
    Path(id): Path<String>,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let data = data();
    let Some(source) = data.skill(&id) else {
        return not_found();
    };
    let locale = data.locale(params.get("locale").map(String::as_str));
    let skill = with_skill_text(source, data, locale);
    let cards: Vec<Value> = data
        .skill_cards
        .get(&id)
        .map(|cards| {
            cards
                .iter()
                .map(|card_id| json!({"id": card_id, "name": data.card_name(locale, card_id)}))
                .collect()
        })
        .unwrap_or_default();
    json_response(json!({
        "version": version(),
        "locale": locale,
        "skill": skill,
        "cards": cards,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use tower::ServiceExt;

    fn app() -> axum::Router {
        let paths = crate::run_dir::HubPaths::new(std::env::temp_dir());
        let hub = std::sync::Arc::new(crate::Hub::new(paths, "test-token".to_string()));
        crate::api::router(hub)
    }

    async fn get(uri: &str) -> (StatusCode, Value) {
        let response = app()
            .oneshot(
                Request::builder()
                    .uri(uri)
                    .header("Authorization", "Bearer test-token")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status();
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        (status, value)
    }

    #[tokio::test]
    async fn card_index_filters_by_text_type_and_scientist() {
        let (status, body) = get("/api/cards?q=亚当&card_type=minion&scientist=true").await;
        assert_eq!(status, StatusCode::OK);
        let items = body["items"].as_array().expect("应返回 items");
        assert!(!items.is_empty());
        assert!(
            items
                .iter()
                .any(|item| item["id"] == "adam-smith" && item["name"] == "亚当·斯密")
        );
        assert!(items.iter().all(|item| item["card_type"] == "minion"));
        assert!(items.iter().all(|item| item["scientist"] == true));

        let (_, body) = get("/api/cards?play=machine&era=modern&q=").await;
        let items = body["items"].as_array().unwrap();
        assert!(!items.is_empty());
        assert!(items.iter().all(|item| {
            item["era"] == "modern"
                && item["play"]
                    .as_array()
                    .is_some_and(|play| play.contains(&Value::String("machine".into())))
        }));
    }

    #[tokio::test]
    async fn card_detail_includes_name_introduction_and_skills() {
        let (status, body) = get("/api/cards/adam-smith").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["card"]["name"], "亚当·斯密");
        assert_eq!(body["card"]["display_cost"], 3);
        let skills = body["skills"].as_array().expect("应返回 skills");
        assert!(!skills.is_empty());
        assert!(skills.iter().any(|skill| skill["name"] == "分工"
            && skill["text"].as_str().is_some_and(|text| !text.is_empty())));

        let (_, hero) = get("/api/cards/abraham-trembley").await;
        assert!(
            hero["card"]["introduction"]
                .as_str()
                .is_some_and(|text| !text.is_empty())
        );
    }

    #[tokio::test]
    async fn skill_index_and_detail_resolve_text_and_cards() {
        let (status, body) = get("/api/skills?q=分工").await;
        assert_eq!(status, StatusCode::OK);
        let items = body["items"].as_array().unwrap();
        assert!(
            items
                .iter()
                .any(|item| item["id"] == "division-of-labor" && item["name"] == "分工")
        );

        let (_, detail) = get("/api/skills/division-of-labor").await;
        assert_eq!(detail["skill"]["name"], "分工");
        assert!(
            detail["skill"]["text"]
                .as_str()
                .is_some_and(|text| text.contains("人科"))
        );
        assert!(
            detail["cards"]
                .as_array()
                .unwrap()
                .iter()
                .any(|card| card["id"] == "adam-smith")
        );
    }

    #[tokio::test]
    async fn unknown_ids_and_locales_fall_back() {
        let (status, body) = get("/api/cards/no-such-card").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["error"], "not_found");
        let (status, _) = get("/api/skills/no-such-skill").await;
        assert_eq!(status, StatusCode::NOT_FOUND);

        let (_, body) = get("/api/cards?locale=en&q=adam-smith").await;
        assert_eq!(body["locale"], "zh-Hans");
        assert_eq!(body["items"][0]["name"], "亚当·斯密");
    }

    #[tokio::test]
    async fn card_routes_require_bearer_token() {
        for uri in [
            "/api/cards",
            "/api/skills",
            "/api/cards/adam-smith",
            "/api/cards/adam-smith/face",
        ] {
            let response = app()
                .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{uri}");
        }
    }
}
