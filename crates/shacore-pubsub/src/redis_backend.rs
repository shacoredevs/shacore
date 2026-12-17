//! Redis Streams backend: one stream per topic, one consumer group per
//! subscription, a `<topic>:dlq` stream for dead letters.

use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use redis::aio::ConnectionManager;
use redis::streams::{
    StreamAutoClaimOptions, StreamId, StreamRangeReply, StreamReadOptions, StreamReadReply,
};
use redis::AsyncCommands;
use shacore_core::error::ShacoreError;
use tokio::sync::watch;
use tokio::task::JoinHandle;

use crate::bus::{run_delivery, DeadLetter, Handler, Outcome, Stats, SubscriptionOptions};

const DEFAULT_MAX_LEN: usize = 100_000;
const DLQ_MAX_LEN: usize = 10_000;
/// How long a blocking read waits. Also the worst-case stop latency.
const READ_BLOCK_MS: usize = 500;
/// Extra client-side patience on top of the block time (network + server).
const READER_TIMEOUT_MARGIN: Duration = Duration::from_secs(5);

pub(crate) struct RedisBus {
    client: redis::Client,
    /// Shared, non-blocking commands (XADD / XACK / XAUTOCLAIM / XRANGE).
    manager: ConnectionManager,
    pub(crate) max_len: usize,
}

fn infra(what: &str, e: impl std::fmt::Display) -> ShacoreError {
    ShacoreError::Infra(format!("pubsub {what}: {e}"))
}

impl RedisBus {
    pub(crate) async fn connect(url: &str) -> Result<Self, ShacoreError> {
        let client = redis::Client::open(url)
            .map_err(|e| ShacoreError::Config(format!("invalid redis URL: {e}")))?;
        let manager = ConnectionManager::new(client.clone())
            .await
            .map_err(|e| infra("connect", e))?;
        Ok(Self {
            client,
            manager,
            max_len: DEFAULT_MAX_LEN,
        })
    }

    pub(crate) async fn publish(&self, topic: &str, payload: &str) -> Result<String, ShacoreError> {
        let mut conn = self.manager.clone();
        redis::cmd("XADD")
            .arg(topic)
            .arg("MAXLEN")
            .arg("~")
            .arg(self.max_len)
            .arg("*")
            .arg("payload")
            .arg(payload)
            .query_async(&mut conn)
            .await
            .map_err(|e| infra("publish", e))
    }

    pub(crate) async fn dead_letters(
        &self,
        topic: &str,
        limit: usize,
    ) -> Result<Vec<DeadLetter>, ShacoreError> {
        let mut conn = self.manager.clone();
        let reply: StreamRangeReply = redis::cmd("XRANGE")
            .arg(format!("{topic}:dlq"))
            .arg("-")
            .arg("+")
            .arg("COUNT")
            .arg(limit)
            .query_async(&mut conn)
            .await
            .map_err(|e| infra("read dead letters", e))?;
        Ok(reply
            .ids
            .iter()
            .map(|e| DeadLetter {
                message_id: e.get::<String>("message_id").unwrap_or_default(),
                subscription: e.get::<String>("subscription").unwrap_or_default(),
                payload: e.get::<String>("payload").unwrap_or_default(),
                error: e.get::<String>("error").unwrap_or_default(),
                attempts: e.get::<u32>("attempts").unwrap_or(0),
            })
            .collect())
    }

    pub(crate) async fn subscribe(
        &self,
        topic: &str,
        group: &str,
        handler: Handler,
        opts: SubscriptionOptions,
        stats: Arc<Stats>,
        stop: watch::Receiver<bool>,
    ) -> Result<Vec<JoinHandle<()>>, ShacoreError> {
        // Create the group at "$": it sees only messages published from now on.
        let mut conn = self.manager.clone();
        let created: Result<(), redis::RedisError> = redis::cmd("XGROUP")
            .arg("CREATE")
            .arg(topic)
            .arg(group)
            .arg("$")
            .arg("MKSTREAM")
            .query_async(&mut conn)
            .await;
        match created {
            Ok(()) => {}
            Err(e) if e.code() == Some("BUSYGROUP") => {} // another instance created it first
            Err(e) => return Err(infra("create consumer group", e)),
        }

        let unique = format!(
            "{}-{:x}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        );
        let mut joins = Vec::new();
        for worker in 0..opts.concurrency {
            // Blocking reads get a dedicated connection so they can't stall
            // everyone else sharing the multiplexed `manager`.
            //
            // The response timeout MUST comfortably exceed the BLOCK time:
            // redis-rs defaults to 500 ms, which equals READ_BLOCK_MS, so an
            // idle read raced its own client-side timeout — and a read that
            // times out client-side can still be answered by the server,
            // stranding the delivered message until the visibility timeout.
            let reader_cfg = redis::AsyncConnectionConfig::new().set_response_timeout(Some(
                Duration::from_millis(READ_BLOCK_MS as u64) + READER_TIMEOUT_MARGIN,
            ));
            let reader = self
                .client
                .get_multiplexed_async_connection_with_config(&reader_cfg)
                .await
                .map_err(|e| infra("open reader connection", e))?;
            let w = Worker {
                topic: topic.to_string(),
                group: group.to_string(),
                consumer: format!("{group}-{unique}-{worker}"),
                handler: handler.clone(),
                opts: opts.clone(),
                stats: stats.clone(),
                manager: self.manager.clone(),
                reclaims: worker == 0,
            };
            joins.push(tokio::spawn(w.run(reader, stop.clone())));
        }
        Ok(joins)
    }
}

struct Worker {
    topic: String,
    group: String,
    consumer: String,
    handler: Handler,
    opts: SubscriptionOptions,
    stats: Arc<Stats>,
    manager: ConnectionManager,
    /// Only one worker per subscription scans for abandoned deliveries.
    reclaims: bool,
}

impl Worker {
    async fn run(self, mut reader: redis::aio::MultiplexedConnection, stop: watch::Receiver<bool>) {
        let reclaim_every = (self.opts.visibility_timeout / 2).max(Duration::from_secs(1));
        let mut last_reclaim = tokio::time::Instant::now();
        let mut clean = true; // false once an ack/DLQ write failed (entry stays pending)
        let read_opts = StreamReadOptions::default()
            .group(&self.group, &self.consumer)
            .count(1)
            .block(READ_BLOCK_MS);

        // Pick up anything a crashed predecessor left behind right away.
        if self.reclaims {
            clean &= self.reclaim().await;
        }
        while !*stop.borrow() {
            if self.reclaims && last_reclaim.elapsed() >= reclaim_every {
                clean &= self.reclaim().await;
                last_reclaim = tokio::time::Instant::now();
            }
            let reply: Result<Option<StreamReadReply>, _> = reader
                .xread_options(&[&self.topic], &[">"], &read_opts)
                .await;
            match reply {
                Ok(Some(r)) => {
                    for entry in r.keys.into_iter().flat_map(|k| k.ids) {
                        clean &= self.handle(&entry).await;
                    }
                }
                Ok(None) => {}
                Err(e) => {
                    self.stats.read_errors.fetch_add(1, Ordering::Relaxed);
                    tracing::error!(topic = %self.topic, error = %e, "pubsub read failed; retrying shortly");
                    tokio::time::sleep(Duration::from_secs(1)).await;
                }
            }
        }
        // Stopped cleanly with nothing left pending → forget this consumer
        // so restarts don't accumulate idle consumers in the group.
        if clean {
            let mut conn = self.manager.clone();
            let _: Result<i64, _> = redis::cmd("XGROUP")
                .arg("DELCONSUMER")
                .arg(&self.topic)
                .arg(&self.group)
                .arg(&self.consumer)
                .query_async(&mut conn)
                .await;
        }
    }

    /// Claim deliveries idle past the visibility timeout and process them.
    async fn reclaim(&self) -> bool {
        let mut ok = true;
        let mut conn = self.manager.clone();
        let min_idle = u64::try_from(self.opts.visibility_timeout.as_millis()).unwrap_or(u64::MAX);
        let mut start = "0-0".to_string();
        for _ in 0..10 {
            let claimed = conn
                .xautoclaim_options(
                    &self.topic,
                    &self.group,
                    &self.consumer,
                    min_idle,
                    &start,
                    StreamAutoClaimOptions::default().count(10),
                )
                .await;
            let reply: redis::streams::StreamAutoClaimReply = match claimed {
                Ok(r) => r,
                Err(e) => {
                    tracing::error!(topic = %self.topic, error = %e, "pubsub reclaim failed");
                    return ok;
                }
            };
            for entry in &reply.claimed {
                tracing::warn!(topic = %self.topic, id = %entry.id, "re-delivering message abandoned by another consumer");
                ok &= self.handle(entry).await;
            }
            if reply.next_stream_id == "0-0" || reply.claimed.is_empty() {
                break;
            }
            start = reply.next_stream_id;
        }
        ok
    }

    /// Process one entry; returns `false` if its final ack/DLQ write failed
    /// (the entry then stays pending and will be reclaimed later).
    async fn handle(&self, entry: &StreamId) -> bool {
        let Some(payload) = entry.get::<String>("payload") else {
            return self
                .dead_letter(entry, "", "entry has no payload field", 0)
                .await;
        };
        match run_delivery(&self.handler, &self.opts, &payload, &self.stats).await {
            Outcome::Done => self.ack(&entry.id).await,
            Outcome::DeadLetter { reason, attempts } => {
                tracing::error!(topic = %self.topic, subscription = %self.group, %reason, attempts, "message dead-lettered");
                self.dead_letter(entry, &payload, &reason, attempts).await
            }
        }
    }

    async fn ack(&self, id: &str) -> bool {
        let mut conn = self.manager.clone();
        let r: Result<i64, _> = conn.xack(&self.topic, &self.group, &[id]).await;
        if let Err(e) = &r {
            tracing::error!(topic = %self.topic, %id, error = %e, "ack failed; message will be redelivered");
        }
        r.is_ok()
    }

    async fn dead_letter(
        &self,
        entry: &StreamId,
        payload: &str,
        reason: &str,
        attempts: u32,
    ) -> bool {
        let mut conn = self.manager.clone();
        let written: Result<String, _> = redis::cmd("XADD")
            .arg(format!("{}:dlq", self.topic))
            .arg("MAXLEN")
            .arg("~")
            .arg(DLQ_MAX_LEN)
            .arg("*")
            .arg("message_id")
            .arg(&entry.id)
            .arg("subscription")
            .arg(&self.group)
            .arg("payload")
            .arg(payload)
            .arg("error")
            .arg(reason)
            .arg("attempts")
            .arg(attempts)
            .query_async(&mut conn)
            .await;
        match written {
            // Only ack once the dead letter is safely stored.
            Ok(_) => {
                self.stats.dead_lettered.fetch_add(1, Ordering::Relaxed);
                self.ack(&entry.id).await
            }
            Err(e) => {
                tracing::error!(topic = %self.topic, error = %e, "could not write dead letter; leaving message pending");
                false
            }
        }
    }
}
