# shacore-pubsub

Typed publish/subscribe with at-least-once delivery, retries with backoff and a dead-letter
stream. Backends: **Redis Streams** (durable, shared across replicas) and **in-memory**
(tests / local dev). `publish = false` for now, like the other infrastructure crates.

```rust
use serde::{Deserialize, Serialize};
use shacore_pubsub::{PubSub, SubscriptionOptions};

#[derive(Serialize, Deserialize)]
struct OrderPlaced { order_id: u64 }

let bus = PubSub::from_env("events").await?;            // REDIS_URL; or PubSub::in_memory()
let orders = bus.topic::<OrderPlaced>("order-placed");

// at start-up, BEFORE anything publishes:
let sub = orders.subscribe("send-email", SubscriptionOptions::default(), |m| async move {
    send_email(m.order_id).await            // Err / panic / timeout => retried, then dead-lettered
}).await?;

orders.publish(&OrderPlaced { order_id: 42 }).await?;
sub.stop().await;                            // on shutdown: waits for in-flight messages
```

## Delivery model

| | |
| --- | --- |
| **At-least-once** | Acknowledged only after the handler returns `Ok`. Crash/timeout ⇒ redelivery, so **handlers must be idempotent**. |
| **Fan-out** | Each *distinct* subscription name receives every message. Instances using the *same* name share the work (each message goes to one of them). |
| **Retries** | In-process, exponential backoff (`backoff_base` doubling to `backoff_max`), up to `max_attempts` (default 5). |
| **Dead letters** | After the last attempt — or immediately for a payload that doesn't deserialise — the message is written to `<topic>:dlq` and acknowledged, so a poison message never blocks the queue. Read them with `bus.dead_letters(topic, limit)`. |
| **Crash recovery (Redis)** | A delivery unacknowledged for `visibility_timeout` (default 5 min) is claimed by another consumer. `validate()` rejects a timeout shorter than the worst-case retry time. |
| **Concurrency** | `SubscriptionOptions::concurrency` parallel handlers per instance. |
| **Isolation** | Handler errors, panics and `handler_timeout` (default 30 s) are contained per message. |

## Know the limits

- **A subscription sees messages published after it was first created.** Create subscriptions at
  start-up; messages sent to a topic nobody subscribed to yet are not retained.
- **No ordering guarantee** (retries and concurrency reorder).
- **Redis streams are trimmed** to about 100 000 entries; a subscription that falls further behind
  than that loses its oldest messages. Dead-letter streams keep about 10 000.
- **A handler that kills the whole process** (abort, OOM) is redelivered after the visibility timeout
  with a fresh attempt count, so a message that crashes the process every time will loop. There is no
  delivery-count cap across crashes yet.
- **Dead letters are not re-driven automatically**; inspect and re-publish them yourself.
- In-memory backend: nothing survives restart and nothing is shared between processes.

## Tests

The behavioural suite (`tests/delivery.rs`) is written once and run against both backends:
`cargo test -p shacore-pubsub` runs the in-memory half; with Redis available,
`REDIS_URL=redis://localhost:6379 cargo test -p shacore-pubsub -- --include-ignored` runs all 18,
including recovery of a message abandoned by a "crashed" consumer.

Part of the [shacore](../../README.md) workspace.

## License

Licensed under either of [Apache License, Version 2.0](../../LICENSE-APACHE) or
[MIT license](../../LICENSE-MIT) at your option.
