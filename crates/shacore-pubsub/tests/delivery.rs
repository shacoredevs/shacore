//! Behavioural tests of the delivery model, written once against the
//! public API and run against BOTH backends: the in-memory bus always, and
//! Redis Streams when `REDIS_URL` is set (`-- --ignored`).

use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use shacore_pubsub::{PubSub, SubscriptionOptions};

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
struct Order {
    id: u32,
}

fn fast() -> SubscriptionOptions {
    SubscriptionOptions {
        max_attempts: 3,
        backoff_base: Duration::from_millis(20),
        backoff_max: Duration::from_millis(100),
        handler_timeout: Duration::from_millis(300),
        concurrency: 1,
        visibility_timeout: Duration::from_secs(5),
    }
}

/// Wait until `cond` holds (or fail after 8 s) — no fixed sleeps.
async fn eventually(what: &str, cond: impl Fn() -> bool) {
    for _ in 0..160 {
        if cond() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("timed out waiting for: {what}");
}

fn unique(prefix: &str) -> String {
    use std::sync::atomic::AtomicU64;
    static N: AtomicU64 = AtomicU64::new(0);
    format!(
        "{prefix}-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    )
}

// ---------------------------------------------------------------- scenarios

async fn fan_out_and_competing(bus: PubSub) {
    let topic = bus.topic::<Order>(&unique("orders"));
    let (a, b, c1, c2) = (
        Arc::new(AtomicUsize::new(0)),
        Arc::new(AtomicUsize::new(0)),
        Arc::new(AtomicUsize::new(0)),
        Arc::new(AtomicUsize::new(0)),
    );
    let mk = |counter: Arc<AtomicUsize>| {
        move |_o: Order| {
            let c = counter.clone();
            async move {
                c.fetch_add(1, Ordering::SeqCst);
                Ok::<_, std::io::Error>(())
            }
        }
    };
    // two different subscription names => each gets every message
    let s1 = topic
        .subscribe("email", fast(), mk(a.clone()))
        .await
        .unwrap();
    let s2 = topic
        .subscribe("audit", fast(), mk(b.clone()))
        .await
        .unwrap();
    // two instances sharing ONE name => they split the work
    let s3 = topic
        .subscribe("worker", fast(), mk(c1.clone()))
        .await
        .unwrap();
    let s4 = topic
        .subscribe("worker", fast(), mk(c2.clone()))
        .await
        .unwrap();

    for id in 0..20 {
        topic.publish(&Order { id }).await.unwrap();
    }
    eventually("fan-out delivery", || {
        a.load(Ordering::SeqCst) == 20
            && b.load(Ordering::SeqCst) == 20
            && c1.load(Ordering::SeqCst) + c2.load(Ordering::SeqCst) == 20
    })
    .await;
    assert_eq!(
        c1.load(Ordering::SeqCst) + c2.load(Ordering::SeqCst),
        20,
        "shared name: each message exactly once"
    );
    for s in [s1, s2, s3, s4] {
        s.stop().await;
    }
}

async fn retries_then_succeeds(bus: PubSub) {
    let topic = bus.topic::<Order>(&unique("retry"));
    let calls = Arc::new(AtomicU32::new(0));
    let c = calls.clone();
    let sub = topic
        .subscribe("flaky", fast(), move |_o| {
            let c = c.clone();
            async move {
                if c.fetch_add(1, Ordering::SeqCst) < 2 {
                    Err("transient")
                } else {
                    Ok(())
                }
            }
        })
        .await
        .unwrap();
    topic.publish(&Order { id: 1 }).await.unwrap();
    eventually("eventual success", || sub.stats().succeeded == 1).await;
    let st = sub.stats();
    assert_eq!((st.attempts, st.retried, st.dead_lettered), (3, 2, 0));
    sub.stop().await;
}

async fn exhausted_retries_dead_letter_and_queue_keeps_flowing(bus: PubSub) {
    let name = unique("poison");
    let topic = bus.topic::<Order>(&name);
    let ok = Arc::new(AtomicUsize::new(0));
    let o = ok.clone();
    let sub = topic
        .subscribe("picky", fast(), move |order| {
            let o = o.clone();
            async move {
                if order.id == 13 {
                    Err("unlucky")
                } else {
                    o.fetch_add(1, Ordering::SeqCst);
                    Ok(())
                }
            }
        })
        .await
        .unwrap();
    for id in [12, 13, 14] {
        topic.publish(&Order { id }).await.unwrap();
    }
    eventually("poison dead-lettered and the rest processed", || {
        sub.stats().dead_lettered == 1 && ok.load(Ordering::SeqCst) == 2
    })
    .await;
    let dead = bus.dead_letters(&name, 10).await.unwrap();
    assert_eq!(dead.len(), 1);
    assert_eq!(dead[0].subscription, "picky");
    assert_eq!(dead[0].attempts, 3);
    assert!(dead[0].payload.contains("13"));
    assert!(dead[0].error.contains("unlucky"));
    sub.stop().await;
}

async fn panic_and_timeout_are_survivable(bus: PubSub) {
    let name = unique("faults");
    let topic = bus.topic::<Order>(&name);
    let opts = SubscriptionOptions {
        max_attempts: 2,
        ..fast()
    };
    let ok = Arc::new(AtomicUsize::new(0));
    let o = ok.clone();
    let sub = topic
        .subscribe("fragile", opts, move |order| {
            let o = o.clone();
            async move {
                match order.id {
                    1 => panic!("handler bug"),
                    2 => tokio::time::sleep(Duration::from_secs(60)).await,
                    _ => {
                        o.fetch_add(1, Ordering::SeqCst);
                    }
                }
                Ok::<_, std::io::Error>(())
            }
        })
        .await
        .unwrap();
    for id in [1, 2, 3] {
        topic.publish(&Order { id }).await.unwrap();
    }
    eventually("two dead letters, one success", || {
        sub.stats().dead_lettered == 2 && ok.load(Ordering::SeqCst) == 1
    })
    .await;
    let reasons: Vec<String> = bus
        .dead_letters(&name, 10)
        .await
        .unwrap()
        .into_iter()
        .map(|d| d.error)
        .collect();
    assert!(
        reasons.iter().any(|r| r.contains("panicked")),
        "{reasons:?}"
    );
    assert!(
        reasons.iter().any(|r| r.contains("timed out")),
        "{reasons:?}"
    );
    sub.stop().await;
}

async fn undeserializable_payload_is_dead_lettered_immediately(bus: PubSub) {
    let name = unique("schema");
    let wrong = bus.topic::<serde_json::Value>(&name);
    let right = bus.topic::<Order>(&name);
    let called = Arc::new(AtomicUsize::new(0));
    let c = called.clone();
    let sub = right
        .subscribe("strict", fast(), move |_o| {
            let c = c.clone();
            async move {
                c.fetch_add(1, Ordering::SeqCst);
                Ok::<_, std::io::Error>(())
            }
        })
        .await
        .unwrap();
    wrong
        .publish(&serde_json::json!({"unexpected": "shape"}))
        .await
        .unwrap();
    eventually("immediate dead-letter", || sub.stats().dead_lettered == 1).await;
    assert_eq!(
        called.load(Ordering::SeqCst),
        0,
        "handler must never see a payload it can't parse"
    );
    assert_eq!(
        sub.stats().retried,
        0,
        "retrying a payload that can't parse is pointless"
    );
    let dead = bus.dead_letters(&name, 10).await.unwrap();
    assert_eq!(dead[0].attempts, 1);
    assert!(dead[0].error.contains("undeserializable"));
    sub.stop().await;
}

async fn concurrency_is_bounded_and_real(bus: PubSub) {
    let topic = bus.topic::<Order>(&unique("par"));
    let (cur, max) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let done = Arc::new(AtomicUsize::new(0));
    let (c, m, d) = (cur.clone(), max.clone(), done.clone());
    let opts = SubscriptionOptions {
        concurrency: 4,
        ..fast()
    };
    let sub = topic
        .subscribe("parallel", opts, move |_o| {
            let (c, m, d) = (c.clone(), m.clone(), d.clone());
            async move {
                let now = c.fetch_add(1, Ordering::SeqCst) + 1;
                m.fetch_max(now, Ordering::SeqCst);
                tokio::time::sleep(Duration::from_millis(150)).await;
                c.fetch_sub(1, Ordering::SeqCst);
                d.fetch_add(1, Ordering::SeqCst);
                Ok::<_, std::io::Error>(())
            }
        })
        .await
        .unwrap();
    for id in 0..12 {
        topic.publish(&Order { id }).await.unwrap();
    }
    eventually("all processed", || done.load(Ordering::SeqCst) == 12).await;
    let peak = max.load(Ordering::SeqCst);
    assert!((2..=4).contains(&peak), "peak parallelism {peak}");
    sub.stop().await;
}

async fn stop_waits_for_the_in_flight_message(bus: PubSub) {
    let topic = bus.topic::<Order>(&unique("drain"));
    let (started, finished) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let (s, f) = (started.clone(), finished.clone());
    let sub = topic
        .subscribe("slow", fast(), move |_o| {
            let (s, f) = (s.clone(), f.clone());
            async move {
                s.fetch_add(1, Ordering::SeqCst);
                tokio::time::sleep(Duration::from_millis(250)).await;
                f.fetch_add(1, Ordering::SeqCst);
                Ok::<_, std::io::Error>(())
            }
        })
        .await
        .unwrap();
    topic.publish(&Order { id: 1 }).await.unwrap();
    eventually("handler started", || started.load(Ordering::SeqCst) == 1).await;
    sub.stop().await;
    assert_eq!(
        finished.load(Ordering::SeqCst),
        1,
        "stop() returned before the in-flight handler finished"
    );
}

// ---------------------------------------------------------------- in-memory

macro_rules! scenarios {
    ($($name:ident),* $(,)?) => {
        mod memory { use super::*; $(
            #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
            async fn $name() { super::$name(PubSub::in_memory()).await; }
        )* }
        mod redis_backend { use super::*; $(
            #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
            #[ignore = "requires a real Redis instance; REDIS_URL must be set"]
            async fn $name() {
                super::$name(PubSub::from_env("test").await.expect("REDIS_URL must be set")).await;
            }
        )* }
    };
}

scenarios!(
    fan_out_and_competing,
    retries_then_succeeds,
    exhausted_retries_dead_letter_and_queue_keeps_flowing,
    panic_and_timeout_are_survivable,
    undeserializable_payload_is_dead_lettered_immediately,
    concurrency_is_bounded_and_real,
    stop_waits_for_the_in_flight_message,
);

// ------------------------------------------------- backend-independent checks

#[tokio::test]
async fn messages_published_before_any_subscription_are_not_retained() {
    let bus = PubSub::in_memory();
    let topic = bus.topic::<Order>("early");
    topic.publish(&Order { id: 1 }).await.unwrap();
    let n = Arc::new(AtomicUsize::new(0));
    let c = n.clone();
    let sub = topic
        .subscribe("late", fast(), move |_o| {
            let c = c.clone();
            async move {
                c.fetch_add(1, Ordering::SeqCst);
                Ok::<_, std::io::Error>(())
            }
        })
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert_eq!(n.load(Ordering::SeqCst), 0);
    sub.stop().await;
}

#[test]
fn options_validation_rejects_unsafe_combinations() {
    let ok = SubscriptionOptions::default();
    assert!(ok.validate().is_ok());
    assert!(SubscriptionOptions {
        max_attempts: 0,
        ..ok.clone()
    }
    .validate()
    .is_err());
    assert!(SubscriptionOptions {
        concurrency: 0,
        ..ok.clone()
    }
    .validate()
    .is_err());
    // visibility shorter than worst-case retry time would cause duplicate deliveries
    let risky = SubscriptionOptions {
        visibility_timeout: Duration::from_secs(10),
        ..ok
    };
    assert!(risky.validate().is_err());
}

#[test]
fn backoff_doubles_and_is_capped() {
    let o = SubscriptionOptions {
        backoff_base: Duration::from_millis(100),
        backoff_max: Duration::from_millis(500),
        ..Default::default()
    };
    let steps: Vec<u128> = (1..=5).map(|a| o.backoff(a).as_millis()).collect();
    assert_eq!(steps, [100, 200, 400, 500, 500]);
}

// ----------------------------------------------------------- redis-only

/// Regression: the blocking `XREADGROUP ... BLOCK 500` read used to race
/// redis-rs's default 500 ms response timeout, so an *idle* subscription
/// logged a read error every few cycles — and a timed-out read can strand
/// a message the server had already handed to us (stuck until the
/// visibility timeout). An idle subscription must see zero read errors,
/// and a message published afterwards must arrive promptly.
#[tokio::test]
#[ignore = "requires a real Redis instance; REDIS_URL must be set"]
async fn redis_idle_blocking_reads_do_not_time_out() {
    let bus = PubSub::from_env("test")
        .await
        .expect("REDIS_URL must be set");
    let topic = bus.topic::<Order>(&unique("idle"));
    let sub = topic
        .subscribe("quiet", fast(), |_o| async { Ok::<_, std::io::Error>(()) })
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_secs(4)).await; // ~8 blocking-read cycles
    assert_eq!(
        sub.stats().read_errors,
        0,
        "idle blocking reads must not time out"
    );
    topic.publish(&Order { id: 1 }).await.unwrap();
    eventually("prompt delivery after idling", || {
        sub.stats().succeeded == 1
    })
    .await;
    assert_eq!(sub.stats().read_errors, 0);
    sub.stop().await;
}

/// A consumer that read a message and crashed without acking: a later
/// subscription must pick it up once the visibility timeout has passed.
#[tokio::test]
#[ignore = "requires a real Redis instance; REDIS_URL must be set"]
async fn redis_redelivers_a_message_abandoned_by_a_crashed_consumer() {
    let url = std::env::var("REDIS_URL").expect("REDIS_URL must be set");
    let bus = PubSub::redis(&url).await.unwrap();
    let name = unique("crash");
    let topic = bus.topic::<Order>(&name);
    let opts = SubscriptionOptions {
        max_attempts: 1,
        handler_timeout: Duration::from_millis(200),
        visibility_timeout: Duration::from_secs(1),
        ..fast()
    };
    // The group must exist before the message is published.
    let seen = Arc::new(AtomicUsize::new(0));
    let s = seen.clone();
    let first = topic
        .subscribe("durable", opts.clone(), move |_o| {
            let s = s.clone();
            async move {
                s.fetch_add(1, Ordering::SeqCst);
                Ok::<_, std::io::Error>(())
            }
        })
        .await
        .unwrap();
    first.stop().await; // the group now exists with no live consumers

    topic.publish(&Order { id: 7 }).await.unwrap();

    // A "crashed" consumer: reads the message, never acks.
    let client = redis::Client::open(url.as_str()).unwrap();
    let mut raw = client.get_multiplexed_async_connection().await.unwrap();
    let got: redis::Value = redis::cmd("XREADGROUP")
        .arg("GROUP")
        .arg("durable")
        .arg("ghost")
        .arg("COUNT")
        .arg(1)
        .arg("STREAMS")
        .arg(&name)
        .arg(">")
        .query_async(&mut raw)
        .await
        .unwrap();
    assert!(
        !matches!(got, redis::Value::Nil),
        "ghost consumer should have received the message"
    );

    tokio::time::sleep(Duration::from_millis(1300)).await; // exceed visibility timeout

    let s = seen.clone();
    let second = topic
        .subscribe("durable", opts, move |_o| {
            let s = s.clone();
            async move {
                s.fetch_add(1, Ordering::SeqCst);
                Ok::<_, std::io::Error>(())
            }
        })
        .await
        .unwrap();
    eventually("abandoned message re-delivered", || {
        second.stats().succeeded == 1
    })
    .await;
    second.stop().await;
}
