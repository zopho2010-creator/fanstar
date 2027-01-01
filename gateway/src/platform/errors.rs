use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::json;

/// A refusal the page can act on: `code` is for programs, `message` is shown to the user.
#[derive(Debug, Clone)]
pub struct Fail {
    pub status: u16,
    pub code: String,
    pub message: String,
    pub detail: Option<String>,
}

pub type Res<T> = Result<T, Fail>;

impl Fail {
    pub fn new(status: u16, code: &str, message: impl Into<String>) -> Self {
        Self { status, code: code.into(), message: message.into(), detail: None }
    }
    pub fn broken(what: impl std::fmt::Display) -> Self {
        tracing::error!("{what}");
        Self::new(500, "broken", "服务器出错，请稍后重试")
    }
}

/// Something that exists but is not yours looks exactly like something that does not exist.
pub fn not_found() -> Fail {
    Fail::new(404, "not_found", "内容不存在")
}

impl From<sqlx::Error> for Fail {
    fn from(error: sqlx::Error) -> Self {
        Self::broken(format_args!("database: {error}"))
    }
}
impl From<std::io::Error> for Fail {
    fn from(error: std::io::Error) -> Self {
        Self::broken(format_args!("files: {error}"))
    }
}
impl From<serde_json::Error> for Fail {
    fn from(error: serde_json::Error) -> Self {
        Self::broken(format_args!("data: {error}"))
    }
}

impl IntoResponse for Fail {
    fn into_response(self) -> Response {
        let mut body = json!({"code": self.code, "message": self.message});
        if let Some(detail) = self.detail {
            body["detail"] = detail.into();
        }
        (StatusCode::from_u16(self.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR), Json(body)).into_response()
    }
}
