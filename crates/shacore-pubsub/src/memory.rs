//! Process-local backend.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio::sync::{watch, Mutex as AsyncMutex};
use tokio::task::JoinHandle;

use crate::bus::{run_delivery, DeadLetter, Handler, Outcome, Stats, SubscriptionOptions};

struct Delivery {
    id: String,
    payload: String,
}

struct Group {
    tx: UnboundedSender<Delivery>,
    rx: Arc<AsyncMutex<UnboundedReceiver<Delivery>>>,
}

#[derive(Default)]
struct TopicState {
    groups: HashMap<String, Group>,
    dead: Vec<DeadLetter>,
}

#[derive(Default)]
pub(crate) struct Memory {
    topics: Arc<Mutex<HashMap<String, TopicState>>>,
    next_id: AtomicU64,
}

impl Memory {
    pub(crate) fn publish(&self, topic: &str, payload: String) -> String {
        let id = format!("{}-0", self.next_id.fetch_add(1, Ordering::Relaxed) + 1);
        let topics = self.topics.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(t) = topics.get(topic) {
            for g in t.groups.values() {
                let _ = g.tx.send(Delivery {
                    id: id.clone(),
                    payload: payload.clone(),
                });
            }
        }
        id
    }

    pub(crate) fn dead_letters(&self, topic: &str, limit: usize) -> Vec<DeadLetter> {
        let topics = self.topics.lock().unwrap_or_else(|p| p.into_inner());
        topics
            .get(topic)
            .map(|t| t.dead.iter().take(limit).cloned().collect())
            .unwrap_or_default()
    }

    pub(crate) fn subscribe(
        &self,
        topic: &str,
        group: &str,
        handler: Handler,
        opts: SubscriptionOptions,
        stats: Arc<Stats>,
        stop: watch::Receiver<bool>,
    ) -> Vec<JoinHandle<()>> {
        let rx = {
            let mut topics = self.topics.lock().unwrap_or_else(|p| p.into_inner());
            let t = topics.entry(topic.to_string()).or_default();
            let g = t.groups.entry(group.to_string()).or_insert_with(|| {
                let (tx, rx) = unbounded_channel();
                Group {
                    tx,
                    rx: Arc::new(AsyncMutex::new(rx)),
                }
            });
            g.rx.clone()
        };
        (0..opts.concurrency)
            .map(|_| {
                let (rx, handler, opts, stats, mut stop) =
                    (rx.clone(), handler.clone(), opts.clone(), stats.clone(), stop.clone());
                let (topics, topic, group) = (self.topics.clone(), topic.to_string(), group.to_string());
                tokio::spawn(async move {
                    loop {
                        let delivery = tokio::select! {
                            d = async { rx.lock().await.recv().await } => match d {
                                Some(d) => d,
                                None => return,
                            },
                            _ = stop.changed() => return,
                        };
                        if let Outcome::DeadLetter { reason, attempts } =
                            run_delivery(&handler, &opts, &delivery.payload, &stats).await
                        {
                            stats.dead_lettered.fetch_add(1, Ordering::Relaxed);
                            tracing::error!(%topic, subscription = %group, %reason, attempts, "message dead-lettered");
                            let mut topics = topics.lock().unwrap_or_else(|p| p.into_inner());
                            topics.entry(topic.clone()).or_default().dead.push(DeadLetter {
                                message_id: delivery.id,
                                subscription: group.clone(),
                                payload: delivery.payload,
                                error: reason,
                                attempts,
                            });
                        }
                    }
                })
            })
            .collect()
    }
}
