//! 玩家建议：分类/对象/正文校验、存储与 HTTP 接口。
//!
//! 写接口 `POST /api/v1/suggestions` 使用 `Authorization: Bearer <token>` 鉴权；
//! 读接口 `GET /api/v1/suggestions` 不鉴权，按状态、分类筛选并做游标分页。
//! 数据库为唯一真相源；未配置数据库时退化为进程内存储，仅供本地开发与测试。

use std::collections::HashMap;
use std::sync::Arc;

use axum::Json;
use axum::extract::rejection::JsonRejection;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use protocol::server::ErrorMessage;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AppState;
use crate::db::{Db, StoredSuggestion, ms_to_utc};
use crate::error::error_message;

/// 建议正文最大字符数。
pub const MAX_CONTENT_CHARS: usize = 1000;

/// 读接口默认返回条数。
pub const DEFAULT_LIMIT: u32 = 50;

/// 读接口单页最大条数。
pub const MAX_LIMIT: u32 = 200;

/// 建议分类。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    Card,
    Mechanic,
    Skill,
    Hero,
    Other,
}

impl Category {
    /// 写入 JSON 与数据库的稳定取值。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Card => "card",
            Self::Mechanic => "mechanic",
            Self::Skill => "skill",
            Self::Hero => "hero",
            Self::Other => "other",
        }
    }

    /// 从查询参数解析；未知取值返回 `None`。
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "card" => Some(Self::Card),
            "mechanic" => Some(Self::Mechanic),
            "skill" => Some(Self::Skill),
            "hero" => Some(Self::Hero),
            "other" => Some(Self::Other),
            _ => None,
        }
    }

    /// 该分类是否必须绑定一个内容对象。
    fn requires_target(self) -> bool {
        matches!(self, Self::Card | Self::Skill | Self::Hero)
    }
}

/// 建议处理状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Pending,
    Considering,
    Accepted,
    Rejected,
    Implemented,
}

impl Status {
    /// 数据库存储值。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Considering => "considering",
            Self::Accepted => "accepted",
            Self::Rejected => "rejected",
            Self::Implemented => "implemented",
        }
    }

    /// 从查询参数解析；未知取值返回 `None`。
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "pending" => Some(Self::Pending),
            "considering" => Some(Self::Considering),
            "accepted" => Some(Self::Accepted),
            "rejected" => Some(Self::Rejected),
            "implemented" => Some(Self::Implemented),
            _ => None,
        }
    }
}

/// 读接口筛选条件。
#[derive(Debug, Clone)]
pub struct ListFilter {
    pub status: Option<Status>,
    pub category: Option<Category>,
    pub limit: u32,
    pub cursor: Option<String>,
}

/// 校验分类、对象与正文；正文须已去首尾空白。
///
/// # Errors
///
/// 对象与分类不匹配或不存在时为 `SUGGESTION_TARGET_INVALID`，正文不在
/// 1–1000 字符内为 `SUGGESTION_CONTENT_INVALID`。
pub fn validate(
    catalog: &rule_engine::data::Catalog,
    category: Category,
    target_id: Option<&str>,
    content: &str,
) -> Result<(), ErrorMessage> {
    let chars = content.trim().chars().count();
    if !(1..=MAX_CONTENT_CHARS).contains(&chars) {
        return Err(error_message(
            "SUGGESTION_CONTENT_INVALID",
            "建议内容需为 1–1000 个字符",
            false,
        ));
    }

    if !category.requires_target() {
        return if target_id.is_some() {
            Err(target_error())
        } else {
            Ok(())
        };
    }
    let Some(id) = target_id else {
        return Err(target_error());
    };
    let exists = match category {
        Category::Card => catalog.cards.contains_key(id),
        Category::Hero => catalog.heroes.contains_key(id),
        Category::Skill => catalog.skill_id(id).is_some(),
        Category::Mechanic | Category::Other => false,
    };
    if exists { Ok(()) } else { Err(target_error()) }
}

/// 建议存储：数据库写穿；未配置数据库时只存进程内。
#[derive(Debug, Default)]
pub struct SuggestionStore {
    db: Option<Arc<Db>>,
    items: Vec<StoredSuggestion>,
}

impl SuggestionStore {
    /// 内存模式，用于未配置数据库的开发与测试。
    pub fn new() -> Self {
        Self::default()
    }

    /// 数据库模式；读写都走数据库。
    pub fn with_database(db: Arc<Db>) -> Self {
        Self {
            db: Some(db),
            items: Vec::new(),
        }
    }

    /// 写入一条建议，返回建议 id。
    ///
    /// # Errors
    ///
    /// 数据库写入失败时返回 `INTERNAL_ERROR`。
    pub async fn submit(
        &mut self,
        account_id: &str,
        category: Category,
        target_id: Option<&str>,
        content: &str,
        at: DateTime<Utc>,
    ) -> Result<String, ErrorMessage> {
        let suggestion_id = format!("s_{}", Uuid::new_v4().simple());
        if let Some(db) = self.db.clone() {
            db.insert_suggestion(
                &suggestion_id,
                account_id,
                category.as_str(),
                target_id,
                content,
                at,
            )
            .await
            .map_err(|error| {
                error_message("INTERNAL_ERROR", &format!("建议存储失败: {error}"), true)
            })?;
        } else {
            self.items.push(StoredSuggestion {
                suggestion_id: suggestion_id.clone(),
                category: category.as_str().to_string(),
                target_id: target_id.map(str::to_string),
                content: content.to_string(),
                status: Status::Pending.as_str().to_string(),
                implementation_note: None,
                created_at: at,
                updated_at: at,
            });
        }
        Ok(suggestion_id)
    }

    /// 按筛选条件读取建议，最新在前。
    ///
    /// # Errors
    ///
    /// 游标不存在或查询失败时返回错误；游标不存在为 `SUGGESTION_FILTER_INVALID`。
    pub async fn list(&self, filter: &ListFilter) -> Result<Vec<StoredSuggestion>, ErrorMessage> {
        if let Some(db) = self.db.clone() {
            let cursor = match filter.cursor.as_deref() {
                Some(id) => match db.suggestion_cursor(id).await.map_err(storage_error)? {
                    Some(row) => Some(row),
                    None => return Err(filter_error()),
                },
                None => None,
            };
            return db
                .load_suggestions(
                    filter.status.map(Status::as_str),
                    filter.category.map(Category::as_str),
                    cursor.as_ref().map(|(at, id)| (*at, id.as_str())),
                    i64::from(filter.limit),
                )
                .await
                .map_err(storage_error);
        }

        let mut rows: Vec<&StoredSuggestion> = self
            .items
            .iter()
            .filter(|row| {
                filter
                    .status
                    .is_none_or(|status| row.status == status.as_str())
            })
            .filter(|row| {
                filter
                    .category
                    .is_none_or(|category| row.category == category.as_str())
            })
            .collect();
        rows.sort_by(|left, right| {
            right
                .created_at
                .cmp(&left.created_at)
                .then_with(|| right.suggestion_id.cmp(&left.suggestion_id))
        });
        let start = match filter.cursor.as_deref() {
            Some(cursor) => match rows.iter().position(|row| row.suggestion_id == cursor) {
                Some(index) => index + 1,
                None => return Err(filter_error()),
            },
            None => 0,
        };
        Ok(rows
            .into_iter()
            .skip(start)
            .take(filter.limit as usize)
            .cloned()
            .collect())
    }
}

/// 写接口请求体。
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SubmitRequest {
    pub category: Category,
    #[serde(default)]
    pub target_id: Option<String>,
    pub content: String,
}

/// 写接口响应体。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmitResponse {
    pub suggestion_id: String,
    pub created_at: DateTime<Utc>,
}

/// 读接口单条建议；不暴露账号 id。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionItem {
    pub suggestion_id: String,
    pub category: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_id: Option<String>,
    pub content: String,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub implementation_note: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// 读接口响应体。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListResponse {
    pub items: Vec<SuggestionItem>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

/// `POST /api/v1/suggestions`：认证后提交一条建议。
pub async fn submit(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Result<Json<SubmitRequest>, JsonRejection>,
) -> Response {
    let Json(request) = match body {
        Ok(body) => body,
        Err(_) => {
            return error_response(
                StatusCode::BAD_REQUEST,
                error_message("BAD_PAYLOAD", "建议请求格式不正确", false),
            );
        }
    };

    let Some(token) = bearer_token(&headers) else {
        return error_response(
            StatusCode::UNAUTHORIZED,
            error_message("AUTH_FAILED", "缺少认证令牌", false),
        );
    };
    let request_auth = protocol::client::AuthRequest::Variant1 {
        token: token.to_string(),
        display_name: None,
    };
    let session = match state.sessions.lock().await.authenticate_with(
        &request_auth,
        state.clock.as_ref(),
        None,
    ) {
        Ok(session) => session,
        Err(error) => return error_response(StatusCode::UNAUTHORIZED, error),
    };

    let target_id = request
        .target_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let content = request.content.trim();
    if let Err(error) = validate(&state.catalog, request.category, target_id, content) {
        return error_response(StatusCode::UNPROCESSABLE_ENTITY, error);
    }

    let now = ms_to_utc(state.clock.now_ms());
    let submitted = state
        .suggestions
        .lock()
        .await
        .submit(
            &session.player_id,
            request.category,
            target_id,
            content,
            now,
        )
        .await;
    match submitted {
        Ok(suggestion_id) => (
            StatusCode::CREATED,
            Json(SubmitResponse {
                suggestion_id,
                created_at: now,
            }),
        )
            .into_response(),
        Err(error) => error_response(StatusCode::INTERNAL_SERVER_ERROR, error),
    }
}

/// `GET /api/v1/suggestions`：按状态、分类筛选，游标分页。
pub async fn list(
    State(state): State<AppState>,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let status = match params
        .get("status")
        .map(String::as_str)
        .filter(|value| !value.is_empty())
    {
        Some(value) => match Status::parse(value) {
            Some(status) => Some(status),
            None => return filter_response(),
        },
        None => None,
    };
    let category = match params
        .get("category")
        .map(String::as_str)
        .filter(|value| !value.is_empty())
    {
        Some(value) => match Category::parse(value) {
            Some(category) => Some(category),
            None => return filter_response(),
        },
        None => None,
    };
    let limit = match params.get("limit") {
        Some(value) => match value.parse::<u32>() {
            Ok(limit) if (1..=MAX_LIMIT).contains(&limit) => limit,
            _ => return filter_response(),
        },
        None => DEFAULT_LIMIT,
    };
    let cursor = params
        .get("cursor")
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let filter = ListFilter {
        status,
        category,
        limit,
        cursor,
    };

    let rows = match state.suggestions.lock().await.list(&filter).await {
        Ok(rows) => rows,
        Err(error) => {
            let status = if error.code == protocol::ErrorCode::SuggestionFilterInvalid {
                StatusCode::BAD_REQUEST
            } else {
                StatusCode::INTERNAL_SERVER_ERROR
            };
            return error_response(status, error);
        }
    };
    let next_cursor = if rows.len() == limit as usize {
        rows.last().map(|row| row.suggestion_id.clone())
    } else {
        None
    };
    let items = rows.into_iter().map(suggestion_item).collect();
    (StatusCode::OK, Json(ListResponse { items, next_cursor })).into_response()
}

fn suggestion_item(row: StoredSuggestion) -> SuggestionItem {
    SuggestionItem {
        suggestion_id: row.suggestion_id,
        category: row.category,
        target_id: row.target_id,
        content: row.content,
        status: row.status,
        implementation_note: row.implementation_note,
        created_at: row.created_at,
        updated_at: row.updated_at,
    }
}

fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

fn error_response(status: StatusCode, error: ErrorMessage) -> Response {
    (status, Json(error)).into_response()
}

fn filter_response() -> Response {
    error_response(StatusCode::BAD_REQUEST, filter_error())
}

fn target_error() -> ErrorMessage {
    error_message(
        "SUGGESTION_TARGET_INVALID",
        "建议对象不存在或与分类不匹配",
        false,
    )
}

fn filter_error() -> ErrorMessage {
    error_message("SUGGESTION_FILTER_INVALID", "筛选条件不合法", false)
}

fn storage_error(error: sqlx::Error) -> ErrorMessage {
    error_message("INTERNAL_ERROR", &format!("建议查询失败: {error}"), true)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chrono::Utc;

    use super::{Category, ListFilter, MAX_CONTENT_CHARS, Status, SuggestionStore, validate};
    use crate::SystemClock;

    fn catalog() -> rule_engine::data::Catalog {
        crate::AppState::new(Arc::new(SystemClock))
            .expect("状态应能装配")
            .catalog
    }

    fn first_id(ids: impl Iterator<Item = String>) -> String {
        ids.min().expect("内容至少有一项")
    }

    #[test]
    fn content_must_be_one_to_max_chars() {
        let catalog = catalog();
        let card = first_id(catalog.cards.keys().cloned());
        assert!(
            validate(&catalog, Category::Card, Some(&card), "").is_err(),
            "空正文应拒绝"
        );
        assert!(
            validate(&catalog, Category::Card, Some(&card), "   ").is_err(),
            "纯空白正文应拒绝"
        );
        assert!(
            validate(
                &catalog,
                Category::Card,
                Some(&card),
                &"字".repeat(MAX_CONTENT_CHARS)
            )
            .is_ok(),
            "上限正文应通过"
        );
        assert!(
            validate(
                &catalog,
                Category::Card,
                Some(&card),
                &"字".repeat(MAX_CONTENT_CHARS + 1)
            )
            .is_err(),
            "超长正文应拒绝"
        );
    }

    #[test]
    fn target_matches_category() {
        let catalog = catalog();
        let card = first_id(catalog.cards.keys().cloned());
        let hero = first_id(catalog.heroes.keys().cloned());
        let skill = first_id(catalog.skills().iter().map(|skill| skill.id.clone()));
        let skill_only = catalog
            .skills()
            .iter()
            .map(|skill| skill.id.clone())
            .find(|id| !catalog.cards.contains_key(id))
            .expect("应存在不属于卡牌 id 的技能");
        let card_only = catalog
            .cards
            .keys()
            .find(|id| catalog.skill_id(id).is_none())
            .cloned()
            .expect("应存在不属于技能 id 的卡牌");
        assert!(validate(&catalog, Category::Card, Some(&card), "建议").is_ok());
        assert!(validate(&catalog, Category::Hero, Some(&hero), "建议").is_ok());
        assert!(validate(&catalog, Category::Skill, Some(&skill), "建议").is_ok());
        assert!(validate(&catalog, Category::Mechanic, None, "建议").is_ok());
        assert!(validate(&catalog, Category::Other, None, "建议").is_ok());

        assert!(validate(&catalog, Category::Card, None, "建议").is_err());
        assert!(validate(&catalog, Category::Card, Some(&skill_only), "建议").is_err());
        assert!(validate(&catalog, Category::Hero, Some(&skill_only), "建议").is_err());
        assert!(validate(&catalog, Category::Skill, Some(&card_only), "建议").is_err());
        assert!(validate(&catalog, Category::Mechanic, Some(&card), "建议").is_err());
        assert!(validate(&catalog, Category::Other, Some(&card), "建议").is_err());
    }

    #[tokio::test]
    async fn memory_store_filters_and_paginates() {
        let mut store = SuggestionStore::new();
        let at = Utc::now();
        let first = store
            .submit("p1", Category::Card, Some("adam-smith"), "第一条", at)
            .await
            .expect("内存写入应成功");
        let second = store
            .submit(
                "p2",
                Category::Mechanic,
                None,
                "第二条",
                at + chrono::Duration::milliseconds(1),
            )
            .await
            .expect("内存写入应成功");
        let third = store
            .submit(
                "p3",
                Category::Hero,
                Some("beethoven"),
                "第三条",
                at + chrono::Duration::milliseconds(2),
            )
            .await
            .expect("内存写入应成功");

        let all = store
            .list(&ListFilter {
                status: None,
                category: None,
                limit: 10,
                cursor: None,
            })
            .await
            .expect("查询应成功");
        assert_eq!(
            all.iter()
                .map(|row| row.suggestion_id.clone())
                .collect::<Vec<_>>(),
            vec![third.clone(), second.clone(), first.clone()],
            "最新在前"
        );

        let cards = store
            .list(&ListFilter {
                status: Some(Status::Pending),
                category: Some(Category::Card),
                limit: 10,
                cursor: None,
            })
            .await
            .expect("查询应成功");
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].suggestion_id, first);

        let page = store
            .list(&ListFilter {
                status: None,
                category: None,
                limit: 2,
                cursor: None,
            })
            .await
            .expect("查询应成功");
        assert_eq!(page.len(), 2);
        let next = store
            .list(&ListFilter {
                status: None,
                category: None,
                limit: 2,
                cursor: Some(page[1].suggestion_id.clone()),
            })
            .await
            .expect("游标查询应成功");
        assert_eq!(next.len(), 1);
        assert_eq!(next[0].suggestion_id, first);

        assert!(
            store
                .list(&ListFilter {
                    status: None,
                    category: None,
                    limit: 2,
                    cursor: Some("missing".to_string()),
                })
                .await
                .is_err(),
            "未知游标应拒绝"
        );
    }
}
