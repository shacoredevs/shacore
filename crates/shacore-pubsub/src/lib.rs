//! # shacore-pubsub
//!
//! Typed publish/subscribe for shacore services — the analog of Encore's
//! `Topic` / `Subscription`. Publish a Rust type; one or more named
//! subscriptions receive it, with retries and a dead-letter stream.
//!
//! ```no_run
//! use serde::{Deserialize, Serialize};
//! use shacore_pubsub::{PubSub, SubscriptionOptions};
//!
//! #[derive(Serialize, Deserialize)]
//! struct OrderPlaced { order_id: u64 }
//!
//! # async fn demo() -> Result<(), Box<dyn std::error::Error>> {
//! let bus = PubSub::from_env("events").await?;          // Redis; or PubSub::in_memory()
//! let orders = bus.topic::<OrderPlaced>("order-placed");
//!
//! // Subscribe at startup, BEFORE anything publishes (see "Delivery model").
//! let email = orders
//!     .subscribe("send-confirmation-email", SubscriptionOptions::default(), |msg| async move {
//!         println!("emailing for order {}", msg.order_id);
//!         Ok::<_, std::io::Error>(())                   // Err => retried, then dead-lettered
//!     })
//!     .await?;
//!
//! orders.publish(&OrderPlaced { order_id: 42 }).await?;
//! email.stop().await;                                    // on shutdown
//! # Ok(()) }
//! ```
//!
//! # Delivery model
//!
//! - **At-least-once.** A message is acknowledged only after the handler
//!   returns `Ok`. A crash or timeout leads to redelivery, so handlers
//!   **must be idempotent**.
//! - **Fan-out by subscription name.** Every *distinct* subscription name
//!   gets its own copy of each message. Instances that subscribe with the
//!   *same* name share the work (each message goes to one of them).
//! - **Retries with backoff.** A failing handler (error, panic or
//!   timeout) is retried in-process up to
//!   [`SubscriptionOptions::max_attempts`] times with exponential backoff.
//!   After that, or immediately if the payload can't be deserialised, the
//!   message moves to the topic's **dead-letter stream** (see
//!   [`PubSub::dead_letters`]) and is acknowledged, so one poison message
//!   never blocks the queue.
//! - **A subscription sees messages published after it was first
//!   created.** Create subscriptions at service start-up; messages
//!   published to a topic nobody has subscribed to yet are not retained
//!   for later subscribers.
//! - **Ordering is not guaranteed** (retries and concurrency reorder).
//!
//! # Backends
//!
//! - [`PubSub::redis`]: Redis Streams with consumer groups. Durable
//!   (subject to Redis persistence settings), shared across replicas,
//!   stale deliveries from crashed consumers are reclaimed after
//!   [`SubscriptionOptions::visibility_timeout`]. Streams are trimmed to
//!   about [`PubSub::max_stream_len`] entries, so a subscription that
//!   falls further behind than that loses its oldest messages.
//! - [`PubSub::in_memory`]: process-local, for tests and local
//!   development. Nothing survives a restart and nothing is shared
//!   between processes.
#![deny(missing_docs)]

mod bus;
mod memory;
mod redis_backend;

pub use bus::{DeadLetter, PubSub, Subscription, SubscriptionOptions, SubscriptionStats, Topic};
