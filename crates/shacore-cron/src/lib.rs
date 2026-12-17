//! # shacore-cron
//!
//! Scheduled jobs for shacore services — the analog of Encore's
//! `CronJob`. Register jobs on a [`Scheduler`], then run it next to your
//! HTTP server until shutdown.
//!
//! ```no_run
//! use std::time::Duration;
//! use shacore_cron::{Schedule, Scheduler};
//!
//! # async fn demo() -> Result<(), Box<dyn std::error::Error>> {
//! let scheduler = Scheduler::new()
//!     // every 5 minutes, aligned to the wall clock (:00, :05, :10 …)
//!     .job("refresh-cache", Schedule::every(Duration::from_secs(300)), || async {
//!         Ok::<_, std::io::Error>(())
//!     })
//!     // 02:30 UTC every day (standard 5-field cron; a 6th leading field adds seconds)
//!     .job("nightly-report", Schedule::cron("30 2 * * *")?, || async {
//!         Ok::<_, std::io::Error>(())
//!     });
//!
//! let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
//! let handle = tokio::spawn(scheduler.run(async { let _ = stopped.await; }));
//! // ... later, on shutdown:
//! let _ = stop.send(());
//! handle.await?;
//! # Ok(()) }
//! ```
//!
//! # Guarantees
//!
//! - **Wall-clock aligned.** An `every(5 min)` job fires at :00, :05, :10…
//!   regardless of when the process started, so every replica agrees on
//!   *which tick* it is.
//! - **No overlap within a process.** If a job is still running when its
//!   next tick arrives, that tick is skipped (and counted), never stacked.
//! - **Failures are isolated.** An `Err`, a panic, or a timeout in one run
//!   is logged and counted; it never stops the scheduler or other jobs.
//! - **Bounded runtime.** Each run is cancelled after
//!   [`Scheduler::job_timeout`] (default 10 minutes) so a hung job can't
//!   block its own future ticks forever.
//! - **Graceful shutdown.** When the shutdown future completes, no new
//!   runs start and in-flight runs get up to [`Scheduler::shutdown_grace`]
//!   to finish.
//! - **Time zone: UTC.** Cron expressions are evaluated in UTC.
//!
//! # Running on several replicas
//!
//! Every replica runs its own scheduler, so by default **a job runs once
//! per replica per tick**. Call [`Scheduler::exclusive`] with a shared
//! [`Cache`](shacore_cache::Cache) (Redis) and replicas race to claim each tick with an atomic
//! `SET NX`; exactly one wins and runs it. This is *at-most-once per tick*
//! and best-effort: if the winner crashes mid-run that tick is lost until
//! the next one, and a job that outlives its period can overlap across
//! replicas (the overlap guard is per process). Make jobs idempotent.
//!
//! # What this is not
//!
//! Not a durable job queue: nothing is persisted, missed ticks (process
//! down) are not replayed, and there is no retry. For retried,
//! at-least-once work use `shacore-pubsub` and publish from a cron job.
#![deny(missing_docs)]

mod schedule;
mod scheduler;

pub use schedule::{Schedule, ScheduleError};
pub use scheduler::{JobStats, Scheduler, StatsReader};
