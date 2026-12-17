//! Public types and the delivery/retry engine shared by both backends.

use std::future::Future;
use std::marker::PhantomData;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::Serialize;
use shacore_core::error::ShacoreError;
use tokio::sync::watch;
use tokio::task::JoinHandle;

use crate::memory::Memory;
use crate::redis_backend::RedisBus;

/// A message that exhausted its retries (or could not be deserialised).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeadLetter {
    /// Id of the original message on the topic.
    pub message_id: String,
    /// The subscription that failed to process it.
    pub subscription: String,
    /// The raw JSON payload, so it can be inspected or re-published.
    pub payload: String,
    /// The last failure reason.
    pub error: String,
    /// How many delivery attempts were made.
    pub attempts: u32,
}

/// Per-subscription delivery policy. Start from [`Default`].
#[derive(Debug, Clone)]
pub struct SubscriptionOptions {
    /// Total tries per message (first delivery included) before it is
    /// dead-lettered. Default 5.
    pub max_attempts: u32,
    /// Delay before the first retry; doubles each time. Default 200 ms.
    pub backoff_base: Duration,
    /// Cap for the retry delay. Default 30 s.
    pub backoff_max: Duration,
    /// Cancel a single handler attempt after this long. Default 30 s.
    pub handler_timeout: Duration,
    /// Messages handled in parallel by this instance. Default 1.
    pub concurrency: usize,
    /// (Redis) A delivery unacknowledged for this long is assumed lost
    /// with a crashed consumer and re-delivered to another. Must exceed
    /// the worst-case time to exhaust retries — [`validate`](Self::validate)
    /// enforces that. Default 5 minutes.
    pub visibility_timeout: Duration,
}

impl Default for SubscriptionOptions {
    fn default() -> Self {
        Self {
            max_attempts: 5,
            backoff_base: Duration::from_millis(200),
            backoff_max: Duration::from_secs(30),
            handler_timeout: Duration::from_secs(30),
            concurrency: 1,
            visibility_timeout: Duration::from_secs(300),
        }
    }
}

impl SubscriptionOptions {
    /// The delay before retrying after attempt number `failed_attempt`
    /// (1-based): `backoff_base`, doubling each time, capped at `backoff_max`.
    #[must_use]
    pub fn backoff(&self, failed_attempt: u32) -> Duration {
        let exp = failed_attempt.saturating_sub(1).min(20);
        self.backoff_base
            .saturating_mul(1u32 << exp)
            .min(self.backoff_max)
    }

    /// Check the options are internally consistent.
    ///
    /// # Errors
    /// [`ShacoreError::Config`] for zero attempts/concurrency, or a
    /// `visibility_timeout` shorter than the worst-case retry time (which
    /// would cause duplicate deliveries while a retry is still running).
    pub fn validate(&self) -> Result<(), ShacoreError> {
        if self.max_attempts == 0 || self.concurrency == 0 {
            return Err(ShacoreError::Config(
                "max_attempts and concurrency must be > 0".into(),
            ));
        }
        let backoffs: Duration = (1..self.max_attempts).map(|a| self.backoff(a)).sum();
        let worst = self.handler_timeout.saturating_mul(self.max_attempts) + backoffs;
        if worst >= self.visibility_timeout {
            return Err(ShacoreError::Config(format!(
                "visibility_timeout ({:?}) must exceed the worst-case retry time ({worst:?}); \
                 lower max_attempts/handler_timeout/backoff or raise visibility_timeout",
                self.visibility_timeout
            )));
        }
        Ok(())
    }
}

/// Counters for one subscription on this instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SubscriptionStats {
    /// Delivery attempts (a message retried 3 times counts 4).
    pub attempts: u64,
    /// Messages handled successfully.
    pub succeeded: u64,
    /// Retries scheduled after a failed attempt.
    pub retried: u64,
    /// Messages moved to the dead-letter stream.
    pub dead_lettered: u64,
    /// Backend read failures (e.g. a dropped Redis connection); the
    /// subscription retries after each. Should stay 0 on a healthy backend.
    pub read_errors: u64,
}

#[derive(Default)]
pub(crate) struct Stats {
    pub attempts: AtomicU64,
    pub succeeded: AtomicU64,
    pub retried: AtomicU64,
    pub dead_lettered: AtomicU64,
    pub read_errors: AtomicU64,
}

/// A running subscription. Dropping it does **not** stop it; call
/// [`stop`](Self::stop) on shutdown.
pub struct Subscription {
    stop: watch::Sender<bool>,
    joins: Vec<JoinHandle<()>>,
    stats: Arc<Stats>,
}

impl Subscription {
    /// Stop taking new messages and wait for in-flight ones to finish.
    pub async fn stop(self) {
        let _ = self.stop.send(true);
        for j in self.joins {
            let _ = j.await;
        }
    }

    /// Current counters.
    #[must_use]
    pub fn stats(&self) -> SubscriptionStats {
        SubscriptionStats {
            attempts: self.stats.attempts.load(Ordering::Relaxed),
            succeeded: self.stats.succeeded.load(Ordering::Relaxed),
            retried: self.stats.retried.load(Ordering::Relaxed),
            dead_lettered: self.stats.dead_lettered.load(Ordering::Relaxed),
            read_errors: self.stats.read_errors.load(Ordering::Relaxed),
        }
    }
}

pub(crate) enum Failure {
    /// The payload isn't a valid `T`; retrying can't help.
    Undeserializable(String),
    /// The handler returned an error.
    Handler(String),
}

pub(crate) type Handler =
    Arc<dyn Fn(String) -> Pin<Box<dyn Future<Output = Result<(), Failure>> + Send>> + Send + Sync>;

pub(crate) enum Outcome {
    Done,
    DeadLetter { reason: String, attempts: u32 },
}

/// Run one delivery through the retry policy.
pub(crate) async fn run_delivery(
    handler: &Handler,
    opts: &SubscriptionOptions,
    raw: &str,
    stats: &Stats,
) -> Outcome {
    let mut reason = String::new();
    for attempt in 1..=opts.max_attempts {
        stats.attempts.fetch_add(1, Ordering::Relaxed);
        // Own task: a panic surfaces as a JoinError instead of killing the worker.
        let mut task = tokio::spawn((handler)(raw.to_string()));
        match tokio::time::timeout(opts.handler_timeout, &mut task).await {
            Ok(Ok(Ok(()))) => {
                stats.succeeded.fetch_add(1, Ordering::Relaxed);
                return Outcome::Done;
            }
            Ok(Ok(Err(Failure::Undeserializable(m)))) => {
                return Outcome::DeadLetter {
                    reason: format!("undeserializable payload: {m}"),
                    attempts: attempt,
                };
            }
            Ok(Ok(Err(Failure::Handler(m)))) => reason = m,
            Ok(Err(join)) if join.is_panic() => reason = "handler panicked".into(),
            Ok(Err(_)) => reason = "handler cancelled".into(),
            Err(_) => {
                task.abort();
                reason = format!("handler timed out after {:?}", opts.handler_timeout);
            }
        }
        if attempt < opts.max_attempts {
            stats.retried.fetch_add(1, Ordering::Relaxed);
            tracing::warn!(attempt, max = opts.max_attempts, %reason, "message handler failed; will retry");
            tokio::time::sleep(opts.backoff(attempt)).await;
        }
    }
    Outcome::DeadLetter {
        reason,
        attempts: opts.max_attempts,
    }
}

pub(crate) enum Backend {
    Memory(Memory),
    Redis(RedisBus),
}

/// Entry point: a message bus. Cheap to clone. Create topics from it with
/// [`topic`](Self::topic).
#[derive(Clone)]
pub struct PubSub {
    pub(crate) backend: Arc<Backend>,
}

impl PubSub {
    /// A process-local bus for tests and local development.
    #[must_use]
    pub fn in_memory() -> Self {
        Self {
            backend: Arc::new(Backend::Memory(Memory::default())),
        }
    }

    /// Connect to Redis (Streams) at `url`.
    ///
    /// # Errors
    /// [`ShacoreError::Config`] for a malformed URL, [`ShacoreError::Infra`]
    /// if Redis is unreachable.
    pub async fn redis(url: &str) -> Result<Self, ShacoreError> {
        Ok(Self {
            backend: Arc::new(Backend::Redis(RedisBus::connect(url).await?)),
        })
    }

    /// Connect using `{NAME}_REDIS_URL`, falling back to `REDIS_URL`.
    ///
    /// # Errors
    /// [`ShacoreError::Config`] if neither is set; otherwise as [`redis`](Self::redis).
    pub async fn from_env(name: &str) -> Result<Self, ShacoreError> {
        let key = format!("{}_REDIS_URL", name.to_uppercase());
        let url = std::env::var(&key)
            .ok()
            .or_else(|| std::env::var("REDIS_URL").ok())
            .ok_or_else(|| {
                ShacoreError::Config(format!("no redis URL found: set {key} or REDIS_URL"))
            })?;
        Self::redis(&url).await
    }

    /// Approximate cap on entries retained per Redis stream (default
    /// 100 000); older entries are trimmed on publish. Ignored by the
    /// in-memory backend.
    #[must_use]
    pub fn max_stream_len(&self) -> usize {
        match &*self.backend {
            Backend::Redis(r) => r.max_len,
            Backend::Memory(_) => usize::MAX,
        }
    }

    /// A typed handle for `name`. `T` is serialised as JSON.
    #[must_use]
    pub fn topic<T>(&self, name: &str) -> Topic<T>
    where
        T: Serialize + DeserializeOwned + Send + 'static,
    {
        Topic {
            bus: self.clone(),
            name: name.to_string(),
            _t: PhantomData,
        }
    }

    /// The most recent dead-lettered messages for `topic` (oldest first, at
    /// most `limit`).
    ///
    /// # Errors
    /// [`ShacoreError::Infra`] if the backend can't be read.
    pub async fn dead_letters(
        &self,
        topic: &str,
        limit: usize,
    ) -> Result<Vec<DeadLetter>, ShacoreError> {
        match &*self.backend {
            Backend::Memory(m) => Ok(m.dead_letters(topic, limit)),
            Backend::Redis(r) => r.dead_letters(topic, limit).await,
        }
    }
}

/// A typed topic. Obtain from [`PubSub::topic`].
pub struct Topic<T> {
    bus: PubSub,
    name: String,
    _t: PhantomData<fn() -> T>,
}

impl<T> Clone for Topic<T> {
    fn clone(&self) -> Self {
        Self {
            bus: self.bus.clone(),
            name: self.name.clone(),
            _t: PhantomData,
        }
    }
}

impl<T> Topic<T>
where
    T: Serialize + DeserializeOwned + Send + 'static,
{
    /// Publish `message`; returns its message id.
    ///
    /// # Errors
    /// [`ShacoreError::Internal`] if `message` can't be serialised,
    /// [`ShacoreError::Infra`] if the backend rejects the write.
    pub async fn publish(&self, message: &T) -> Result<String, ShacoreError> {
        let payload = serde_json::to_string(message)
            .map_err(|e| ShacoreError::Internal(format!("could not serialise message: {e}")))?;
        match &*self.bus.backend {
            Backend::Memory(m) => Ok(m.publish(&self.name, payload)),
            Backend::Redis(r) => r.publish(&self.name, &payload).await,
        }
    }

    /// Start a subscription named `name`. See the [crate docs](crate) for
    /// the delivery model. `handler` returns `Ok(())` to acknowledge; any
    /// `Display` error is retried per `opts`.
    ///
    /// # Errors
    /// [`ShacoreError::Config`] if `opts` is invalid, [`ShacoreError::Infra`]
    /// if the backend can't set the subscription up.
    pub async fn subscribe<F, Fut, E>(
        &self,
        name: &str,
        opts: SubscriptionOptions,
        handler: F,
    ) -> Result<Subscription, ShacoreError>
    where
        F: Fn(T) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<(), E>> + Send + 'static,
        E: std::fmt::Display,
    {
        opts.validate()?;
        let handler: Handler = Arc::new(move |raw: String| match serde_json::from_str::<T>(&raw) {
            Err(e) => Box::pin(async move { Err(Failure::Undeserializable(e.to_string())) }),
            Ok(msg) => {
                let fut = handler(msg);
                Box::pin(async move { fut.await.map_err(|e| Failure::Handler(e.to_string())) })
            }
        });
        let (stop_tx, stop_rx) = watch::channel(false);
        let stats = Arc::new(Stats::default());
        let joins = match &*self.bus.backend {
            Backend::Memory(m) => {
                m.subscribe(&self.name, name, handler, opts, stats.clone(), stop_rx)
            }
            Backend::Redis(r) => {
                r.subscribe(&self.name, name, handler, opts, stats.clone(), stop_rx)
                    .await?
            }
        };
        Ok(Subscription {
            stop: stop_tx,
            joins,
            stats,
        })
    }
}
