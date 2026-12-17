//! Per-client rate limiting: an in-process token bucket keyed by client IP.
//!
//! Enabled through [`crate::security::SecurityConfig::rate_limit`] (or
//! `SHACORE_RATE_LIMIT_PER_MINUTE` / `SHACORE_RATE_LIMIT_BURST`). Over-limit
//! requests get `429 Too Many Requests`, a JSON `resource_exhausted` body
//! and a `Retry-After` header. `/healthz`, `/readyz` and `/metrics` are
//! exempt so probes and scrapers can't be locked out.
//!
//! # Scope — read this before relying on it
//!
//! The buckets live in this process's memory. With N replicas a client
//! can get up to N× the limit, and a restart forgets everyone. That is
//! the right trade-off for abuse protection and accidental-loop
//! protection, but it is **not** a billing-grade quota; for that, enforce
//! limits at the gateway/ingress (or build on `shacore-cache`'s Redis).
//!
//! # Which IP is "the client"?
//!
//! By default the TCP peer address. Behind a reverse proxy that would be
//! the proxy for every request, so set
//! [`trusted_proxy_hops`](crate::security::SecurityConfig::trusted_proxy_hops)
//! to the number of proxies in front of you; the limiter then reads that
//! many entries from the *right* of `X-Forwarded-For` (the part your own
//! infrastructure wrote). With `0` the header is ignored entirely, so a
//! client can't evade the limit by spoofing it.
//!
//! # Memory
//!
//! At most [`RateLimitConfig::max_tracked_clients`] buckets are held;
//! idle (fully refilled) entries are dropped first, then the least
//! recently seen, so an attacker rotating source addresses cannot grow it
//! without bound.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::extract::{ConnectInfo, Request};
use axum::http::{header, HeaderValue};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use shacore_core::error::ShacoreError;

use crate::error::ApiError;

/// Rate-limit settings. Build with [`RateLimitConfig::per_minute`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RateLimitConfig {
    /// Sustained requests per minute per client.
    pub per_minute: u32,
    /// Bucket capacity: how many requests may arrive back-to-back.
    pub burst: u32,
    /// Upper bound on distinct clients tracked at once.
    pub max_tracked_clients: usize,
}

impl RateLimitConfig {
    /// `n` requests per minute sustained, with a burst equal to `n`.
    #[must_use]
    pub fn per_minute(n: u32) -> Self {
        Self {
            per_minute: n,
            burst: n,
            max_tracked_clients: 10_000,
        }
    }

    /// Override the burst capacity.
    #[must_use]
    pub fn burst(mut self, burst: u32) -> Self {
        self.burst = burst;
        self
    }

    /// Check the settings are usable.
    ///
    /// # Errors
    /// [`ShacoreError::Config`] if any value is zero.
    pub fn validate(&self) -> Result<(), ShacoreError> {
        if self.per_minute == 0 || self.burst == 0 || self.max_tracked_clients == 0 {
            return Err(ShacoreError::Config(
                "rate limit: per_minute, burst and max_tracked_clients must all be > 0".into(),
            ));
        }
        Ok(())
    }
}

struct Bucket {
    tokens: f64,
    last: Instant,
}

/// The token-bucket limiter itself. Cheap to share behind an `Arc`.
pub struct RateLimiter {
    cfg: RateLimitConfig,
    buckets: Mutex<HashMap<IpAddr, Bucket>>,
}

impl RateLimiter {
    /// Create a limiter from a (validated) config.
    #[must_use]
    pub fn new(cfg: RateLimitConfig) -> Self {
        Self {
            cfg,
            buckets: Mutex::new(HashMap::new()),
        }
    }

    /// Number of clients currently tracked (for tests and metrics).
    #[must_use]
    pub fn tracked_clients(&self) -> usize {
        self.buckets.lock().map(|b| b.len()).unwrap_or(0)
    }

    /// Spend one token for `ip` at time `now`.
    ///
    /// # Errors
    /// `Err(retry_after)` when the bucket is empty.
    pub fn check_at(&self, ip: IpAddr, now: Instant) -> Result<(), Duration> {
        let rate = f64::from(self.cfg.per_minute) / 60.0; // tokens per second
        let cap = f64::from(self.cfg.burst);
        // A poisoned lock only means another request panicked mid-update;
        // the map is still structurally valid, so keep serving.
        let mut map = self.buckets.lock().unwrap_or_else(|p| p.into_inner());

        if !map.contains_key(&ip) && map.len() >= self.cfg.max_tracked_clients {
            // Drop clients idle long enough to be full again (they carry no
            // information), then, if still at capacity, the stalest one.
            map.retain(|_, b| {
                b.tokens + now.saturating_duration_since(b.last).as_secs_f64() * rate < cap
            });
            if map.len() >= self.cfg.max_tracked_clients {
                if let Some(oldest) = map.iter().min_by_key(|(_, b)| b.last).map(|(k, _)| *k) {
                    map.remove(&oldest);
                }
            }
        }

        let b = map.entry(ip).or_insert(Bucket {
            tokens: cap,
            last: now,
        });
        let elapsed = now.saturating_duration_since(b.last).as_secs_f64();
        b.tokens = (b.tokens + elapsed * rate).min(cap);
        b.last = now;
        if b.tokens >= 1.0 {
            b.tokens -= 1.0;
            Ok(())
        } else {
            Err(Duration::from_secs_f64((1.0 - b.tokens) / rate))
        }
    }
}

/// Work out the client address for a request. See the module docs.
#[must_use]
pub fn client_ip(req: &Request, trusted_proxy_hops: usize) -> Option<IpAddr> {
    let peer = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|c| c.0.ip());
    if trusted_proxy_hops == 0 {
        return peer;
    }
    let forwarded: Vec<&str> = req
        .headers()
        .get_all("x-forwarded-for")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .map(str::trim)
        .collect();
    forwarded
        .len()
        .checked_sub(trusted_proxy_hops)
        .and_then(|i| forwarded.get(i))
        .and_then(|s| s.parse().ok())
        .or(peer)
}

/// Axum middleware body: reject with 429 when the client is over limit.
pub(crate) async fn middleware(
    limiter: std::sync::Arc<RateLimiter>,
    hops: usize,
    req: Request,
    next: Next,
) -> Response {
    let path = req.uri().path();
    if matches!(path, "/healthz" | "/readyz" | "/metrics") {
        return next.run(req).await;
    }
    if let Some(ip) = client_ip(&req, hops) {
        if let Err(wait) = limiter.check_at(ip, Instant::now()) {
            let secs = wait.as_secs_f64().ceil().max(1.0) as u64;
            let mut resp = ApiError::resource_exhausted("rate limit exceeded").into_response();
            if let Ok(v) = HeaderValue::from_str(&secs.to_string()) {
                resp.headers_mut().insert(header::RETRY_AFTER, v);
            }
            return resp;
        }
    }
    // No peer address (e.g. a unit test without ConnectInfo): fail open
    // rather than reject everything; the engine always supplies it.
    next.run(req).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{Request as HttpRequest, StatusCode};
    use axum::routing::get;
    use axum::Router;
    use std::sync::Arc;
    use tower::util::ServiceExt;

    fn ip(n: u8) -> IpAddr {
        IpAddr::from([10, 0, 0, n])
    }

    #[test]
    fn burst_then_reject_then_refill() {
        let rl = RateLimiter::new(RateLimitConfig::per_minute(60).burst(3));
        let t0 = Instant::now();
        for _ in 0..3 {
            assert!(rl.check_at(ip(1), t0).is_ok());
        }
        let wait = rl.check_at(ip(1), t0).unwrap_err();
        assert!(wait > Duration::ZERO && wait <= Duration::from_secs(1));
        // 60/min = 1 token/s
        assert!(rl.check_at(ip(1), t0 + Duration::from_millis(1100)).is_ok());
        assert!(rl
            .check_at(ip(1), t0 + Duration::from_millis(1100))
            .is_err());
    }

    #[test]
    fn clients_are_independent() {
        let rl = RateLimiter::new(RateLimitConfig::per_minute(60).burst(1));
        let t0 = Instant::now();
        assert!(rl.check_at(ip(1), t0).is_ok());
        assert!(rl.check_at(ip(1), t0).is_err());
        assert!(rl.check_at(ip(2), t0).is_ok());
    }

    #[test]
    fn memory_is_bounded_under_address_rotation() {
        let mut cfg = RateLimitConfig::per_minute(60).burst(1);
        cfg.max_tracked_clients = 50;
        let rl = RateLimiter::new(cfg);
        let t0 = Instant::now();
        for i in 0..=255u8 {
            let _ = rl.check_at(ip(i), t0);
            assert!(rl.tracked_clients() <= 50);
        }
    }

    #[test]
    fn validate_rejects_zeroes() {
        assert!(RateLimitConfig::per_minute(0).validate().is_err());
        assert!(RateLimitConfig::per_minute(10).burst(0).validate().is_err());
        assert!(RateLimitConfig::per_minute(10).validate().is_ok());
    }

    fn req_from(peer: &str, xff: Option<&str>) -> Request {
        let mut b = HttpRequest::get("/x");
        if let Some(x) = xff {
            b = b.header("x-forwarded-for", x);
        }
        let mut r = b.body(Body::empty()).unwrap();
        r.extensions_mut().insert(ConnectInfo(
            format!("{peer}:1234").parse::<SocketAddr>().unwrap(),
        ));
        r
    }

    #[test]
    fn xff_ignored_unless_proxies_are_trusted() {
        let r = req_from("1.1.1.1", Some("9.9.9.9"));
        assert_eq!(client_ip(&r, 0), Some("1.1.1.1".parse().unwrap()));
    }

    #[test]
    fn xff_reads_from_the_right_so_spoofed_prefix_is_ignored() {
        // client spoofs "6.6.6.6"; our one proxy appended the real address.
        let r = req_from("10.0.0.1", Some("6.6.6.6, 203.0.113.7"));
        assert_eq!(client_ip(&r, 1), Some("203.0.113.7".parse().unwrap()));
        let r = req_from("10.0.0.1", Some("6.6.6.6, 203.0.113.7, 10.0.0.9"));
        assert_eq!(client_ip(&r, 2), Some("203.0.113.7".parse().unwrap()));
        // fewer entries than hops → fall back to the peer
        let r = req_from("10.0.0.1", Some("203.0.113.7"));
        assert_eq!(client_ip(&r, 3), Some("10.0.0.1".parse().unwrap()));
    }

    #[tokio::test]
    async fn middleware_returns_429_with_retry_after_but_exempts_probes() {
        let limiter = Arc::new(RateLimiter::new(RateLimitConfig::per_minute(60).burst(2)));
        let app = Router::new()
            .route("/x", get(|| async { "ok" }))
            .route("/healthz", get(|| async { "ok" }))
            .layer(axum::middleware::from_fn(
                move |req: Request, next: Next| middleware(limiter.clone(), 0, req, next),
            ));
        let mut codes = vec![];
        for _ in 0..4 {
            let resp = app
                .clone()
                .oneshot(req_from("1.1.1.1", None))
                .await
                .unwrap();
            if resp.status() == StatusCode::TOO_MANY_REQUESTS {
                assert!(resp.headers().get("retry-after").is_some());
            }
            codes.push(resp.status());
        }
        assert_eq!(
            codes,
            [200, 200, 429, 429].map(|c| StatusCode::from_u16(c).unwrap())
        );
        for _ in 0..5 {
            let mut r = HttpRequest::get("/healthz").body(Body::empty()).unwrap();
            r.extensions_mut()
                .insert(ConnectInfo("1.1.1.1:1".parse::<SocketAddr>().unwrap()));
            assert_eq!(
                app.clone().oneshot(r).await.unwrap().status(),
                StatusCode::OK
            );
        }
    }
}
