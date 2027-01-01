//! What is said when something cannot be done: OpenAI's shape for an error, with the
//! code a Jatayu that asked acts on.

use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Json, Response};
use jatayu_models::error::{CommandError, codes};
use jatayu_models::remote::wire::{Refusal, RefusalBody};

pub(crate) struct Refused {
    status: StatusCode,
    message: String,
    code: String,
    param: Option<&'static str>,
    /// When to try again, in seconds.
    retry_after: Option<u64>,
}

pub(crate) type Answer<T> = Result<T, Refused>;

impl Refused {
    pub(crate) fn new(status: StatusCode, code: &str, message: impl Into<String>) -> Self {
        Self { status, message: message.into(), code: code.into(), param: None, retry_after: None }
    }

    /// What was sent is not something that can be answered.
    pub(crate) fn invalid(param: &'static str, message: impl Into<String>) -> Self {
        let refused = Self::new(StatusCode::BAD_REQUEST, codes::INVALID, message);
        Self { param: Some(param), ..refused }
    }

    /// The model that was named is not here, said to a Jatayu: it wants no other.
    pub(crate) fn no_model(message: impl Into<String>) -> Self {
        let refused = Self::new(StatusCode::NOT_FOUND, codes::NOT_FOUND, message);
        Self { param: Some("model"), ..refused }
    }

    /// Not yet, but soon.
    pub(crate) fn later(status: StatusCode, code: &str, message: String, secs: u64) -> Self {
        Self { retry_after: Some(secs), ..Self::new(status, code, message) }
    }

    pub(crate) fn no_such_route() -> Self {
        Self::new(
            StatusCode::NOT_FOUND,
            codes::NOT_FOUND,
            "There is nothing here. This server hears (/v1/audio/transcriptions), speaks \
             (/v1/audio/speech), decides (/v1/decisions) and paints (/v1/images/generations). It \
             has no chat model.",
        )
    }
}

impl From<CommandError> for Refused {
    fn from(e: CommandError) -> Self {
        let status = match e.code.as_str() {
            codes::INVALID | codes::UNREADABLE => StatusCode::BAD_REQUEST,
            codes::NOT_FOUND => StatusCode::NOT_FOUND,
            codes::TOO_LARGE => StatusCode::PAYLOAD_TOO_LARGE,
            codes::BUSY | codes::RATE_LIMITED => StatusCode::TOO_MANY_REQUESTS,
            codes::UNSUPPORTED => StatusCode::NOT_IMPLEMENTED,
            codes::TIMED_OUT => StatusCode::GATEWAY_TIMEOUT,
            codes::FORBIDDEN => StatusCode::FORBIDDEN,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        };
        let retry_after = (status == StatusCode::TOO_MANY_REQUESTS).then_some(5);
        Self { retry_after, ..Self::new(status, &e.code, e.message) }
    }
}

impl IntoResponse for Refused {
    fn into_response(self) -> Response {
        let kind = match self.status {
            StatusCode::UNAUTHORIZED => "authentication_error",
            StatusCode::TOO_MANY_REQUESTS => "rate_limit_error",
            status if status.is_server_error() => "server_error",
            _ => "invalid_request_error",
        };
        let body = Refusal {
            error: RefusalBody {
                message: self.message,
                kind: kind.into(),
                param: self.param.map(Into::into),
                code: Some(self.code),
            },
        };
        let mut response = (self.status, Json(body)).into_response();
        if let Some(secs) = self.retry_after {
            response.headers_mut().insert(header::RETRY_AFTER, secs.into());
        }
        if self.status == StatusCode::UNAUTHORIZED {
            let bearer = header::HeaderValue::from_static("Bearer");
            response.headers_mut().insert(header::WWW_AUTHENTICATE, bearer);
        }
        response
    }
}
