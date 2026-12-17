//! Structured API errors, matching the format documented for
//! `#[shacore::api]` handlers: a gRPC-style error code (for
//! interoperability with gRPC-based services, same rationale Encore
//! gives for this choice), a human-readable message, and optional
//! structured details — serialized as
//! `{"code": "...", "message": "...", "details": ...}` with the
//! matching HTTP status.

use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::Value;

/// A gRPC-interoperable error code, each mapped to a specific HTTP
/// status via [`ErrCode::http_status`]. Deliberately the same code set
/// and naming as gRPC's own status codes — not a shacore invention —
/// specifically so an error from a shacore HTTP API and an error from a
/// gRPC service mean the same thing to a client that speaks both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrCode {
    /// Not an error — included for completeness/interop with gRPC, not
    /// expected to be constructed for an actual error response.
    Ok,
    /// The operation was canceled, typically by the caller.
    Canceled,
    /// Unknown error; used when no more specific code applies.
    Unknown,
    /// The caller supplied an invalid argument.
    InvalidArgument,
    /// The operation expired before it could complete.
    DeadlineExceeded,
    /// The requested entity was not found.
    NotFound,
    /// The entity the caller tried to create already exists.
    AlreadyExists,
    /// The caller does not have permission to perform this operation.
    PermissionDenied,
    /// Some resource has been exhausted (e.g. a rate limit).
    ResourceExhausted,
    /// The system is not in a state required for the operation.
    FailedPrecondition,
    /// The operation was aborted, typically due to a concurrency conflict.
    Aborted,
    /// The operation was attempted past the valid range.
    OutOfRange,
    /// The operation is not implemented or not supported.
    Unimplemented,
    /// Internal error — something the caller cannot fix.
    Internal,
    /// The service is currently unavailable; safe to retry.
    Unavailable,
    /// Unrecoverable data loss or corruption.
    DataLoss,
    /// The request does not have valid authentication credentials.
    Unauthenticated,
}

impl ErrCode {
    /// The `snake_case` string representation used in the serialized
    /// error body's `"code"` field.
    pub fn as_str(&self) -> &'static str {
        match self {
            ErrCode::Ok => "ok",
            ErrCode::Canceled => "canceled",
            ErrCode::Unknown => "unknown",
            ErrCode::InvalidArgument => "invalid_argument",
            ErrCode::DeadlineExceeded => "deadline_exceeded",
            ErrCode::NotFound => "not_found",
            ErrCode::AlreadyExists => "already_exists",
            ErrCode::PermissionDenied => "permission_denied",
            ErrCode::ResourceExhausted => "resource_exhausted",
            ErrCode::FailedPrecondition => "failed_precondition",
            ErrCode::Aborted => "aborted",
            ErrCode::OutOfRange => "out_of_range",
            ErrCode::Unimplemented => "unimplemented",
            ErrCode::Internal => "internal",
            ErrCode::Unavailable => "unavailable",
            ErrCode::DataLoss => "data_loss",
            ErrCode::Unauthenticated => "unauthenticated",
        }
    }

    /// The HTTP status this code maps to.
    ///
    /// `Canceled` maps to the non-standard-but-widely-used 499 "Client
    /// Closed Request" (nginx's convention, also what gRPC-Gateway and
    /// Encore itself use) — [`axum::http::StatusCode::from_u16`] accepts
    /// any numeric code in the valid 100-999 range regardless of whether
    /// it has a registered reason phrase, so this is safe even though
    /// 499 isn't in the official IANA registry.
    pub fn http_status(&self) -> axum::http::StatusCode {
        use axum::http::StatusCode;
        match self {
            ErrCode::Ok => StatusCode::OK,
            ErrCode::Canceled => {
                StatusCode::from_u16(499).expect("499 is numerically a valid HTTP status code")
            }
            ErrCode::Unknown => StatusCode::INTERNAL_SERVER_ERROR,
            ErrCode::InvalidArgument => StatusCode::BAD_REQUEST,
            ErrCode::DeadlineExceeded => StatusCode::GATEWAY_TIMEOUT,
            ErrCode::NotFound => StatusCode::NOT_FOUND,
            ErrCode::AlreadyExists => StatusCode::CONFLICT,
            ErrCode::PermissionDenied => StatusCode::FORBIDDEN,
            ErrCode::ResourceExhausted => StatusCode::TOO_MANY_REQUESTS,
            ErrCode::FailedPrecondition => StatusCode::BAD_REQUEST,
            ErrCode::Aborted => StatusCode::CONFLICT,
            ErrCode::OutOfRange => StatusCode::BAD_REQUEST,
            ErrCode::Unimplemented => StatusCode::NOT_IMPLEMENTED,
            ErrCode::Internal => StatusCode::INTERNAL_SERVER_ERROR,
            ErrCode::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
            ErrCode::DataLoss => StatusCode::INTERNAL_SERVER_ERROR,
            ErrCode::Unauthenticated => StatusCode::UNAUTHORIZED,
        }
    }
}

/// A structured API error: return this (or a `Result<_, ApiError>`) from
/// a `#[shacore::api]` handler and it serializes to
/// `{"code": "...", "message": "...", "details": ...}` with the matching
/// HTTP status, automatically — no manual `IntoResponse` impl needed at
/// the call site.
///
/// # Examples
///
/// ```
/// use shacore_api::error::ApiError;
///
/// async fn get_widget(id: u64) -> Result<&'static str, ApiError> {
///     if id == 0 {
///         return Err(ApiError::not_found("widget not found"));
///     }
///     Ok("a widget")
/// }
/// ```
#[derive(Debug)]
pub struct ApiError {
    /// The error's category — determines both the serialized `"code"`
    /// string and the HTTP status.
    pub code: ErrCode,

    /// A human-readable description of what went wrong.
    pub message: String,

    /// Optional structured detail data, returned to the caller alongside
    /// the message. `None` serializes as JSON `null`, matching the
    /// documented response shape.
    pub details: Option<Value>,
}

impl ApiError {
    /// Construct an [`ApiError`] with the given code and message, no details.
    pub fn new(code: ErrCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            details: None,
        }
    }

    /// Attach structured details to this error, returned to the caller
    /// alongside the message.
    pub fn with_details(mut self, details: Value) -> Self {
        self.details = Some(details);
        self
    }
}

/// Shorthand constructors, one per [`ErrCode`] variant — mirrors the
/// `APIError.notFound(...)`-style shorthand documented for Encore's
/// `APIError`, so handler code reads the same way.
impl ApiError {
    /// Shorthand for `ApiError::new(ErrCode::Canceled, ...)`.
    pub fn canceled(message: impl Into<String>) -> Self {
        Self::new(ErrCode::Canceled, message)
    }
    /// Shorthand for `ApiError::new(ErrCode::Unknown, ...)`.
    pub fn unknown(message: impl Into<String>) -> Self {
        Self::new(ErrCode::Unknown, message)
    }
    /// Shorthand for `ApiError::new(ErrCode::InvalidArgument, ...)`.
    pub fn invalid_argument(message: impl Into<String>) -> Self {
        Self::new(ErrCode::InvalidArgument, message)
    }
    /// Shorthand for `ApiError::new(ErrCode::DeadlineExceeded, ...)`.
    pub fn deadline_exceeded(message: impl Into<String>) -> Self {
        Self::new(ErrCode::DeadlineExceeded, message)
    }
    /// Shorthand for `ApiError::new(ErrCode::NotFound, ...)`.
    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(ErrCode::NotFound, message)
    }
    /// Shorthand for `ApiError::new(ErrCode::AlreadyExists, ...)`.
    pub fn already_exists(message: impl Into<String>) -> Self {
        Self::new(ErrCode::AlreadyExists, message)
    }
    /// Shorthand for `ApiError::new(ErrCode::PermissionDenied, ...)`.
    pub fn permission_denied(message: impl Into<String>) -> Self {
        Self::new(ErrCode::PermissionDenied, message)
    }
    /// Shorthand for `ApiError::new(ErrCode::ResourceExhausted, ...)`.
    pub fn resource_exhausted(message: impl Into<String>) -> Self {
        Self::new(ErrCode::ResourceExhausted, message)
    }
    /// Shorthand for `ApiError::new(ErrCode::FailedPrecondition, ...)`.
    pub fn failed_precondition(message: impl Into<String>) -> Self {
        Self::new(ErrCode::FailedPrecondition, message)
    }
    /// Shorthand for `ApiError::new(ErrCode::Aborted, ...)`.
    pub fn aborted(message: impl Into<String>) -> Self {
        Self::new(ErrCode::Aborted, message)
    }
    /// Shorthand for `ApiError::new(ErrCode::OutOfRange, ...)`.
    pub fn out_of_range(message: impl Into<String>) -> Self {
        Self::new(ErrCode::OutOfRange, message)
    }
    /// Shorthand for `ApiError::new(ErrCode::Unimplemented, ...)`.
    pub fn unimplemented(message: impl Into<String>) -> Self {
        Self::new(ErrCode::Unimplemented, message)
    }
    /// Shorthand for `ApiError::new(ErrCode::Internal, ...)`.
    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(ErrCode::Internal, message)
    }
    /// Shorthand for `ApiError::new(ErrCode::Unavailable, ...)`.
    pub fn unavailable(message: impl Into<String>) -> Self {
        Self::new(ErrCode::Unavailable, message)
    }
    /// Shorthand for `ApiError::new(ErrCode::DataLoss, ...)`.
    pub fn data_loss(message: impl Into<String>) -> Self {
        Self::new(ErrCode::DataLoss, message)
    }
    /// Shorthand for `ApiError::new(ErrCode::Unauthenticated, ...)`.
    pub fn unauthenticated(message: impl Into<String>) -> Self {
        Self::new(ErrCode::Unauthenticated, message)
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code.as_str(), self.message)
    }
}

impl std::error::Error for ApiError {}

/// Any [`shacore_core::error::ShacoreError`] (a kernel-level
/// config/infra/internal failure) converts into an `ApiError` with code
/// [`ErrCode::Internal`] — callers can `?`-propagate a `ShacoreError`
/// straight out of a handler that returns `Result<_, ApiError>` without
/// writing a manual `.map_err(...)` at every call site.
impl From<shacore_core::error::ShacoreError> for ApiError {
    fn from(err: shacore_core::error::ShacoreError) -> Self {
        ApiError::internal(err.to_string())
    }
}

/// A [`garde::Report`] (the result of a failed `#[derive(garde::Validate)]`
/// check — see [`crate::garde`]) converts into an `ApiError` with code
/// [`ErrCode::InvalidArgument`] and structured field-level details, so
/// `payload.validate()?` works directly in a handler returning
/// `Result<_, ApiError>`.
///
/// Each field's error message(s) are grouped under that field's path in
/// `details` as an array — a `garde::Report` can carry more than one
/// error for the same field (e.g. a string failing both a length and a
/// pattern rule), so this doesn't just keep the last one.
impl From<garde::Report> for ApiError {
    fn from(report: garde::Report) -> Self {
        let mut details = serde_json::Map::new();
        for (path, error) in report.iter() {
            details
                .entry(path.to_string())
                .or_insert_with(|| Value::Array(Vec::new()))
                .as_array_mut()
                .expect("just inserted as Value::Array above")
                .push(Value::String(error.message().to_string()));
        }
        ApiError::invalid_argument("validation failed").with_details(Value::Object(details))
    }
}

/// # Server-side errors are redacted
///
/// For [`ErrCode::Internal`], [`ErrCode::Unknown`] and
/// [`ErrCode::DataLoss`] the real message (often a database error, file
/// path, or connection string fragment) is **logged** at `error` level but
/// the client only sees `"internal server error"`. Messages for client
/// errors (400/401/403/404/429…) are returned as written, since the caller
/// can act on them.
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = self.code.http_status();
        let redact = matches!(
            self.code,
            ErrCode::Internal | ErrCode::Unknown | ErrCode::DataLoss
        );
        let (message, details) = if redact {
            tracing::error!(code = self.code.as_str(), error = %self.message, "server error");
            ("internal server error".to_string(), None)
        } else {
            (self.message, self.details)
        };
        let body = serde_json::json!({
            "code": self.code.as_str(),
            "message": message,
            "details": details,
        });
        (status, Json(body)).into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::to_bytes;

    #[tokio::test]
    async fn not_found_serializes_to_the_documented_shape() {
        let err = ApiError::not_found("sprocket not found");
        let response = err.into_response();

        assert_eq!(response.status(), axum::http::StatusCode::NOT_FOUND);

        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let json: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["code"], "not_found");
        assert_eq!(json["message"], "sprocket not found");
        assert_eq!(json["details"], Value::Null);
    }

    #[tokio::test]
    async fn internal_errors_never_leak_their_message_to_the_client() {
        let err = ApiError::internal(
            "password authentication failed for user \"shacore\" at db.internal:5432",
        )
        .with_details(serde_json::json!({"dsn": "postgres://u:p@h/db"}));
        let response = err.into_response();
        assert_eq!(
            response.status(),
            axum::http::StatusCode::INTERNAL_SERVER_ERROR
        );
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let text = String::from_utf8_lossy(&body);
        assert!(
            !text.contains("db.internal") && !text.contains("postgres://"),
            "{text}"
        );
        assert!(text.contains("internal server error"));
        assert!(text.contains("\"code\":\"internal\""));
    }

    #[tokio::test]
    async fn client_errors_keep_their_message_and_details() {
        let r = ApiError::invalid_argument("bad")
            .with_details(serde_json::json!({"f": ["x"]}))
            .into_response();
        let body = to_bytes(r.into_body(), usize::MAX).await.unwrap();
        let text = String::from_utf8_lossy(&body);
        assert!(text.contains("\"bad\"") && text.contains("\"f\""));
    }

    #[test]
    fn every_code_has_a_status_and_string() {
        // Exercises every variant so a future addition to the enum that
        // forgets to extend `as_str`/`http_status` fails to compile
        // (non-exhaustive match) rather than panicking at runtime.
        let codes = [
            ErrCode::Ok,
            ErrCode::Canceled,
            ErrCode::Unknown,
            ErrCode::InvalidArgument,
            ErrCode::DeadlineExceeded,
            ErrCode::NotFound,
            ErrCode::AlreadyExists,
            ErrCode::PermissionDenied,
            ErrCode::ResourceExhausted,
            ErrCode::FailedPrecondition,
            ErrCode::Aborted,
            ErrCode::OutOfRange,
            ErrCode::Unimplemented,
            ErrCode::Internal,
            ErrCode::Unavailable,
            ErrCode::DataLoss,
            ErrCode::Unauthenticated,
        ];
        for code in codes {
            let _ = code.as_str();
            let _ = code.http_status();
        }
    }

    #[test]
    fn unauthenticated_maps_to_401() {
        assert_eq!(
            ErrCode::Unauthenticated.http_status(),
            axum::http::StatusCode::UNAUTHORIZED
        );
    }

    #[test]
    fn shacore_error_converts_to_internal() {
        let core_err = shacore_core::error::ShacoreError::Infra("db down".into());
        let api_err: ApiError = core_err.into();
        assert_eq!(api_err.code, ErrCode::Internal);
        assert!(api_err.message.contains("db down"));
    }

    #[test]
    fn garde_report_converts_with_grouped_field_details() {
        use garde::Validate;

        #[derive(garde::Validate)]
        struct TestInput {
            #[garde(length(min = 3))]
            name: String,
        }

        let bad = TestInput {
            name: "ab".to_string(),
        };
        let report = bad
            .validate()
            .expect_err("2-char name should fail min-length-3");
        let api_err: ApiError = report.into();

        assert_eq!(api_err.code, ErrCode::InvalidArgument);
        let details = api_err
            .details
            .expect("garde conversion always sets details");
        assert!(details["name"].is_array());
        assert!(!details["name"].as_array().unwrap().is_empty());
    }

    #[test]
    fn garde_report_groups_multiple_errors_on_the_same_field() {
        use garde::Validate;

        #[derive(garde::Validate)]
        struct TestInput {
            #[garde(length(min = 10), ascii)]
            name: String,
        }

        // Fails both the length AND ascii rules at once.
        let bad = TestInput {
            name: "é".to_string(),
        };
        let report = bad.validate().expect_err("should fail both rules");
        let api_err: ApiError = report.into();

        let details = api_err
            .details
            .expect("garde conversion always sets details");
        let name_errors = details["name"].as_array().expect("name should be an array");
        assert_eq!(
            name_errors.len(),
            2,
            "expected both the length and ascii errors to be grouped together, got: {name_errors:?}"
        );
    }
}
