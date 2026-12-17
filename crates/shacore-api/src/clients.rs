//! Service-to-service HTTP clients.
//!
//! One shacore application is usually several services. When one of them
//! needs another, it declares a [`ServiceClient`] for it and calls it over
//! HTTP:
//!
//! ```no_run
//! use shacore::clients::{self, ServiceClient};
//!
//! static BILLING: ServiceClient = ServiceClient::new("billing");
//!
//! async fn fetch_invoices() -> Result<String, clients::reqwest::Error> {
//!     BILLING
//!         .get("/invoices")
//!         .send()
//!         .await?
//!         .error_for_status()?
//!         .text()
//!         .await
//! }
//! ```
//!
//! [`ServiceClient::new`] is a `const fn`, so a client can live in a
//! `static`. Every client in the process shares **one** connection pool.
//!
//! # Where does `"billing"` point?
//!
//! The address of a service is deployment configuration, never source
//! code. The client reads it from the environment variable
//! `SHACORE_SERVICE_<NAME>_URL`, with the name upper-cased and `-` turned
//! into `_`: for `"billing"` that is `SHACORE_SERVICE_BILLING_URL`, for
//! `"user-events"` it is `SHACORE_SERVICE_USER_EVENTS_URL`. The value is
//! the base URL, for example `http://billing:8080`; a path prefix such as
//! `http://gateway.internal/billing` is allowed.
//!
//! In a single-process deployment that hosts several services you point
//! every variable at the same address; in Kubernetes you point each at its
//! own Service. Call [`ServiceClient::check`] during start-up to fail fast
//! on a missing or malformed value instead of on the first request.
//!
//! # Security properties
//!
//! * **No request can leave for another host.** The path you pass must
//!   begin with a single `/`; `//host`, absolute URLs, backslashes, control
//!   characters and `..` segments are rejected, so user input interpolated
//!   into a path cannot redirect the request (SSRF).
//! * **Redirects are never followed**, so a bearer token or cookie you
//!   attached cannot be forwarded to a different host by a `3xx`.
//! * **Base URLs are validated**: only `http`/`https`, a host is required,
//!   and credentials, queries and fragments inside the URL are refused
//!   (put secrets in headers). The value of a malformed variable is never
//!   logged or put in an error, since it may contain a secret.
//! * **Bounded by default**: a 5 s connect timeout and a 30 s total
//!   timeout. Override per request with
//!   [`RequestBuilder::timeout`](reqwest::RequestBuilder::timeout).
//!
//! A configuration or path error surfaces from `.send()` as an ordinary
//! [`reqwest::Error`] (a "builder error"), so one `?` handles everything;
//! the specific cause is logged once at `error` level.
//!
//! Not provided (yet): automatic propagation of the request id and
//! authentication to the called service. Forward what you need explicitly
//! with [`RequestBuilder::header`](reqwest::RequestBuilder::header).

use std::sync::OnceLock;
use std::time::Duration;

pub use reqwest;
use reqwest::{Client, Method, RequestBuilder};
use shacore_core::naming::is_valid_service_name;

/// Connect timeout of the shared pool.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// Total (connect + response) timeout of the shared pool.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// The pool every [`ServiceClient`] in the process shares.
fn pool() -> &'static Client {
    static POOL: OnceLock<Client> = OnceLock::new();
    POOL.get_or_init(|| {
        Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            // Never follow redirects: see the module docs.
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(concat!("shacore-client/", env!("CARGO_PKG_VERSION")))
            .build()
            .expect("the shared HTTP client configuration is static and valid")
    })
}

/// Why a [`ServiceClient`] could not produce a request.
///
/// The text never contains the configured URL (it may hold a secret).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientError {
    /// The `SHACORE_SERVICE_<NAME>_URL` variable is not set.
    NotConfigured {
        /// The service name.
        service: &'static str,
        /// The environment variable that was looked up.
        var: String,
    },
    /// The variable is set but is not an acceptable base URL.
    InvalidBaseUrl {
        /// The service name.
        service: &'static str,
        /// The environment variable that was read.
        var: String,
        /// What is wrong, without echoing the value.
        reason: &'static str,
    },
    /// The request path is not acceptable.
    InvalidPath {
        /// The service name.
        service: &'static str,
        /// What is wrong, without echoing the path.
        reason: &'static str,
    },
}

impl std::fmt::Display for ClientError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotConfigured { service, var } => {
                write!(f, "service `{service}` is not configured: set {var}")
            }
            Self::InvalidBaseUrl {
                service,
                var,
                reason,
            } => write!(f, "{var} for service `{service}` is invalid: {reason}"),
            Self::InvalidPath { service, reason } => {
                write!(f, "invalid request path for service `{service}`: {reason}")
            }
        }
    }
}

impl std::error::Error for ClientError {}

/// A handle for calling another service of the application over HTTP.
///
/// See the [module documentation](self) for configuration and security
/// behaviour.
pub struct ServiceClient {
    name: &'static str,
    /// The resolved base URL (no trailing `/`), computed on first use.
    base: OnceLock<Result<String, ClientError>>,
}

impl ServiceClient {
    /// Create a client for the service called `name`.
    ///
    /// `const`, so it can initialise a `static`. The name must be a valid
    /// DNS label (lowercase letters, digits and single hyphens; starts with
    /// a letter, does not end with a hyphen; at most 63 bytes). Because
    /// this is evaluated at compile time for a `static`, an invalid name is
    /// a **compile error**.
    ///
    /// # Panics
    ///
    /// Panics (at compile time inside a `static`/`const`) on an invalid name:
    ///
    /// ```compile_fail
    /// use shacore::clients::ServiceClient;
    /// static BAD: ServiceClient = ServiceClient::new("Not_Valid");
    /// ```
    pub const fn new(name: &'static str) -> Self {
        assert!(
            is_valid_service_name(name),
            "invalid service name: use lowercase letters, digits and single hyphens, \
             starting with a letter, at most 63 characters"
        );
        Self {
            name,
            base: OnceLock::new(),
        }
    }

    /// The service name this client was created with.
    pub const fn name(&self) -> &'static str {
        self.name
    }

    /// Name of the environment variable holding this service's base URL.
    pub fn env_var(&self) -> String {
        env_var_for(self.name)
    }

    /// Verify the base URL is configured and acceptable. Call this at
    /// start-up so a deployment mistake fails the boot, not the first call.
    pub fn check(&self) -> Result<(), ClientError> {
        self.base_url().map(|_| ())
    }

    fn base_url(&self) -> Result<&str, ClientError> {
        self.base
            .get_or_init(|| {
                let var = self.env_var();
                match std::env::var(&var) {
                    Ok(v) => parse_base_url(&v).map_err(|reason| ClientError::InvalidBaseUrl {
                        service: self.name,
                        var,
                        reason,
                    }),
                    Err(std::env::VarError::NotPresent) => Err(ClientError::NotConfigured {
                        service: self.name,
                        var,
                    }),
                    Err(std::env::VarError::NotUnicode(_)) => Err(ClientError::InvalidBaseUrl {
                        service: self.name,
                        var,
                        reason: "not valid UTF-8",
                    }),
                }
            })
            .as_ref()
            .map(String::as_str)
            .map_err(Clone::clone)
    }

    /// Resolve `path` against the service's base URL.
    fn url_for(&self, path: &str) -> Result<String, ClientError> {
        let base = self.base_url()?;
        validate_path(path).map_err(|reason| ClientError::InvalidPath {
            service: self.name,
            reason,
        })?;
        Ok(format!("{base}{path}"))
    }

    /// Start a request with an arbitrary method.
    pub fn request(&self, method: Method, path: &str) -> RequestBuilder {
        match self.url_for(path) {
            Ok(url) => pool().request(method, url),
            Err(e) => {
                tracing::error!(service = self.name, error = %e, "service client request rejected");
                // An empty URL makes `.send()` fail with a builder error,
                // which keeps the caller's error type a plain `reqwest::Error`.
                pool().request(method, "")
            }
        }
    }

    /// Start a `GET` request.
    pub fn get(&self, path: &str) -> RequestBuilder {
        self.request(Method::GET, path)
    }

    /// Start a `POST` request.
    pub fn post(&self, path: &str) -> RequestBuilder {
        self.request(Method::POST, path)
    }

    /// Start a `PUT` request.
    pub fn put(&self, path: &str) -> RequestBuilder {
        self.request(Method::PUT, path)
    }

    /// Start a `PATCH` request.
    pub fn patch(&self, path: &str) -> RequestBuilder {
        self.request(Method::PATCH, path)
    }

    /// Start a `DELETE` request.
    pub fn delete(&self, path: &str) -> RequestBuilder {
        self.request(Method::DELETE, path)
    }

    /// Start a `HEAD` request.
    pub fn head(&self, path: &str) -> RequestBuilder {
        self.request(Method::HEAD, path)
    }
}

impl std::fmt::Debug for ServiceClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Deliberately omits the resolved URL.
        f.debug_struct("ServiceClient")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

fn env_var_for(name: &str) -> String {
    let mut v = String::from("SHACORE_SERVICE_");
    v.extend(name.chars().map(|c| {
        if c == '-' {
            '_'
        } else {
            c.to_ascii_uppercase()
        }
    }));
    v.push_str("_URL");
    v
}

/// Validate a configured base URL and return it without a trailing `/`.
fn parse_base_url(raw: &str) -> Result<String, &'static str> {
    let raw = raw.trim();
    let (scheme, rest) = raw
        .split_once("://")
        .ok_or("must be an absolute http:// or https:// URL")?;
    if scheme != "http" && scheme != "https" {
        return Err("scheme must be http or https");
    }
    if rest.is_empty() {
        return Err("a host is required");
    }
    if raw.contains(['?', '#']) {
        return Err("must not contain a query string or fragment");
    }
    if raw.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("must not contain whitespace or control characters");
    }
    let authority = rest.split('/').next().unwrap_or("");
    if authority.is_empty() {
        return Err("a host is required");
    }
    if authority.contains('@') {
        return Err("must not contain credentials; send them in a header instead");
    }
    // Make sure the whole thing really is a URL.
    reqwest::Url::parse(raw).map_err(|_| "is not a valid URL")?;
    Ok(raw.trim_end_matches('/').to_string())
}

/// Validate the path of a request.
fn validate_path(path: &str) -> Result<(), &'static str> {
    if !path.starts_with('/') {
        return Err("must start with `/`");
    }
    if path.starts_with("//") {
        return Err("must not start with `//`");
    }
    if path.contains('\\') {
        return Err("must not contain a backslash");
    }
    if path.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("must not contain whitespace or control characters");
    }
    let before_query = path.split(['?', '#']).next().unwrap_or("");
    if before_query
        .split('/')
        .any(|seg| seg == ".." || seg.eq_ignore_ascii_case("%2e%2e"))
    {
        return Err("must not contain `..` segments");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_var_naming() {
        assert_eq!(env_var_for("billing"), "SHACORE_SERVICE_BILLING_URL");
        assert_eq!(
            env_var_for("user-events"),
            "SHACORE_SERVICE_USER_EVENTS_URL"
        );
    }

    #[test]
    fn base_url_validation() {
        assert_eq!(
            parse_base_url("http://billing:8080/").unwrap(),
            "http://billing:8080"
        );
        assert_eq!(
            parse_base_url(" https://gw.internal/billing ").unwrap(),
            "https://gw.internal/billing"
        );
        for bad in [
            "billing:8080",
            "ftp://x",
            "http://",
            "http:///x",
            "http://user:pw@host",
            "http://host?x=1",
            "http://host#f",
            "http://ho st",
            "file:///etc/passwd",
        ] {
            assert!(parse_base_url(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn path_validation_blocks_host_changes() {
        for ok in ["/", "/invoices", "/invoices/42?x=1", "/a/b..c"] {
            assert!(validate_path(ok).is_ok(), "{ok}");
        }
        for bad in [
            "invoices",
            "//evil.test/x",
            "http://evil.test/",
            "/a\\b",
            "/a b",
            "/a\nb",
            "/../secret",
            "/a/../b",
            "/a/%2e%2E/b",
        ] {
            assert!(validate_path(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn errors_never_contain_the_configured_value() {
        let e = ClientError::InvalidBaseUrl {
            service: "billing",
            var: env_var_for("billing"),
            reason: parse_base_url("http://user:hunter2@host").unwrap_err(),
        };
        assert!(!e.to_string().contains("hunter2"));
    }
}
