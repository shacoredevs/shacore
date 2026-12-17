//! The runtime: one timer loop per job, isolated executions.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use shacore_cache::Cache;
use tokio::sync::watch;

use crate::schedule::Schedule;

type JobFn =
    Arc<dyn Fn() -> Pin<Box<dyn Future<Output = Result<(), String>> + Send>> + Send + Sync>;

/// How long a claimed tick stays claimed. It only has to outlive clock
/// skew between replicas; keys expire by themselves.
const CLAIM_TTL: Duration = Duration::from_secs(600);

#[derive(Default)]
struct Stats {
    runs: AtomicU64,
    failures: AtomicU64,
    skipped_overlap: AtomicU64,
    skipped_not_leader: AtomicU64,
    running: AtomicBool,
}

struct Job {
    name: String,
    schedule: Schedule,
    run: JobFn,
    stats: Arc<Stats>,
}

/// A point-in-time copy of one job's counters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobStats {
    /// The job's registered name.
    pub name: String,
    /// Executions started on this replica.
    pub runs: u64,
    /// Executions that returned `Err`, panicked, or timed out.
    pub failures: u64,
    /// Ticks skipped because the previous run was still going.
    pub skipped_overlap: u64,
    /// Ticks another replica claimed first (only with [`Scheduler::exclusive`]).
    pub skipped_not_leader: u64,
    /// Whether an execution is in flight right now.
    pub running: bool,
}

/// A cheap, cloneable view of the counters, usable while the scheduler
/// runs (e.g. to expose from a status endpoint). Get one with
/// [`Scheduler::stats`] *before* calling [`Scheduler::run`].
#[derive(Clone)]
pub struct StatsReader(Vec<(String, Arc<Stats>)>);

impl StatsReader {
    /// Snapshot every job's counters.
    #[must_use]
    pub fn snapshot(&self) -> Vec<JobStats> {
        self.0
            .iter()
            .map(|(name, s)| JobStats {
                name: name.clone(),
                runs: s.runs.load(Ordering::Relaxed),
                failures: s.failures.load(Ordering::Relaxed),
                skipped_overlap: s.skipped_overlap.load(Ordering::Relaxed),
                skipped_not_leader: s.skipped_not_leader.load(Ordering::Relaxed),
                running: s.running.load(Ordering::Relaxed),
            })
            .collect()
    }
}

/// Collects jobs and runs them. See the [crate docs](crate).
pub struct Scheduler {
    jobs: Vec<Job>,
    cache: Option<Cache>,
    timeout: Duration,
    grace: Duration,
}

impl Default for Scheduler {
    fn default() -> Self {
        Self::new()
    }
}

impl Scheduler {
    /// An empty scheduler: 10-minute per-run timeout, 30-second shutdown grace.
    #[must_use]
    pub fn new() -> Self {
        Self {
            jobs: vec![],
            cache: None,
            timeout: Duration::from_secs(600),
            grace: Duration::from_secs(30),
        }
    }

    /// Register a job. `f` is called once per tick and returns the future
    /// to run; any `Display` error is logged and counted as a failure.
    /// Names should be unique — they key the cross-replica claims.
    #[must_use]
    pub fn job<F, Fut, E>(mut self, name: &str, schedule: Schedule, f: F) -> Self
    where
        F: Fn() -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<(), E>> + Send + 'static,
        E: std::fmt::Display,
    {
        let run: JobFn = Arc::new(move || {
            let fut = f();
            Box::pin(async move { fut.await.map_err(|e| e.to_string()) })
        });
        self.jobs.push(Job {
            name: name.to_string(),
            schedule,
            run,
            stats: Arc::new(Stats::default()),
        });
        self
    }

    /// Make each tick run on **one replica only**, chosen by an atomic
    /// claim in the shared `cache` (use a Redis-backed one; an in-memory
    /// cache only coordinates within one process). If the cache is
    /// unreachable the job runs anyway and a warning is logged:
    /// availability is preferred over exclusivity, so keep jobs idempotent.
    #[must_use]
    pub fn exclusive(mut self, cache: Cache) -> Self {
        self.cache = Some(cache);
        self
    }

    /// Cancel any single run that takes longer than `timeout` (default 10 minutes).
    #[must_use]
    pub fn job_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// How long [`run`](Self::run) waits for in-flight runs after the
    /// shutdown signal before giving up on them (default 30 s).
    #[must_use]
    pub fn shutdown_grace(mut self, grace: Duration) -> Self {
        self.grace = grace;
        self
    }

    /// A handle for reading per-job counters while the scheduler runs.
    #[must_use]
    pub fn stats(&self) -> StatsReader {
        StatsReader(
            self.jobs
                .iter()
                .map(|j| (j.name.clone(), j.stats.clone()))
                .collect(),
        )
    }

    /// Run every job until `shutdown` completes, then stop scheduling and
    /// wait (up to the grace period) for in-flight runs. Spawn it:
    /// `tokio::spawn(scheduler.run(ctx_shutdown))`.
    pub async fn run(self, shutdown: impl Future<Output = ()> + Send + 'static) {
        let (tx, rx) = watch::channel(false);
        tokio::spawn(async move {
            shutdown.await;
            let _ = tx.send(true);
        });

        let instance = format!(
            "{}-{:x}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        );
        let timeout = self.timeout;
        let all_stats: Vec<Arc<Stats>> = self.jobs.iter().map(|j| j.stats.clone()).collect();
        let mut loops = Vec::new();
        for job in self.jobs {
            let (cache, rx, instance) = (self.cache.clone(), rx.clone(), instance.clone());
            loops.push(tokio::spawn(job_loop(job, cache, timeout, rx, instance)));
        }
        for l in loops {
            let _ = l.await;
        }

        // Loops have stopped scheduling; let in-flight executions drain.
        let deadline = tokio::time::Instant::now() + self.grace;
        while all_stats.iter().any(|s| s.running.load(Ordering::Acquire)) {
            if tokio::time::Instant::now() >= deadline {
                tracing::warn!("cron shutdown grace expired with jobs still running");
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
}

async fn job_loop(
    job: Job,
    cache: Option<Cache>,
    timeout: Duration,
    mut shutdown: watch::Receiver<bool>,
    instance: String,
) {
    let job = Arc::new(job);
    let mut last_tick = DateTime::<Utc>::MIN_UTC;

    if job.schedule.immediate() && !*shutdown.borrow() {
        let tick = Utc::now();
        fire(&job, &cache, timeout, tick, &instance).await;
        last_tick = tick;
    }

    loop {
        if *shutdown.borrow() {
            return;
        }
        let now = Utc::now();
        // `max` guarantees progress even if the timer wakes a hair early.
        let Some(next) = job.schedule.next_after(now.max(last_tick)) else {
            tracing::warn!(job = %job.name, "schedule has no further ticks; job retired");
            return;
        };
        let delay = (next - now).to_std().unwrap_or(Duration::ZERO);
        tokio::select! {
            () = tokio::time::sleep(delay) => {}
            _ = shutdown.changed() => return,
        }
        last_tick = next;
        fire(&job, &cache, timeout, next, &instance).await;
    }
}

/// Decide whether this tick runs here, and if so start it (without
/// waiting for it to finish).
async fn fire(
    job: &Arc<Job>,
    cache: &Option<Cache>,
    timeout: Duration,
    tick: DateTime<Utc>,
    instance: &str,
) {
    // Cheap local check first: never stack runs.
    if job.stats.running.swap(true, Ordering::AcqRel) {
        job.stats.skipped_overlap.fetch_add(1, Ordering::Relaxed);
        tracing::warn!(job = %job.name, "previous run still in progress; skipping this tick");
        return;
    }

    if let Some(cache) = cache {
        let key = format!("shacore:cron:{}:{}", job.name, tick.timestamp_millis());
        match cache
            .set_if_absent(&key, instance.to_string(), CLAIM_TTL)
            .await
        {
            Ok(true) => {}
            Ok(false) => {
                job.stats.running.store(false, Ordering::Release);
                job.stats.skipped_not_leader.fetch_add(1, Ordering::Relaxed);
                tracing::debug!(job = %job.name, "tick claimed by another replica");
                return;
            }
            Err(e) => {
                tracing::warn!(job = %job.name, error = %e, "could not claim tick; running anyway");
            }
        }
    }

    job.stats.runs.fetch_add(1, Ordering::Relaxed);
    let job = job.clone();
    tokio::spawn(async move {
        // Clears `running` even if this task itself is torn down.
        struct Clear<'a>(&'a AtomicBool);
        impl Drop for Clear<'_> {
            fn drop(&mut self) {
                self.0.store(false, Ordering::Release);
            }
        }
        let _clear = Clear(&job.stats.running);

        // Run in its own task so a panic is caught as a `JoinError`.
        let mut handle = tokio::spawn((job.run)());
        let failure = match tokio::time::timeout(timeout, &mut handle).await {
            Ok(Ok(Ok(()))) => None,
            Ok(Ok(Err(msg))) => Some(format!("returned an error: {msg}")),
            Ok(Err(join)) if join.is_panic() => Some("panicked".to_string()),
            Ok(Err(_)) => Some("was cancelled".to_string()),
            Err(_) => {
                handle.abort();
                Some(format!("timed out after {timeout:?}"))
            }
        };
        match failure {
            None => tracing::info!(job = %job.name, tick = %tick, "cron job finished"),
            Some(why) => {
                job.stats.failures.fetch_add(1, Ordering::Relaxed);
                tracing::error!(job = %job.name, tick = %tick, "cron job {why}");
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    fn stats_of(r: &StatsReader, name: &str) -> JobStats {
        r.snapshot().into_iter().find(|s| s.name == name).unwrap()
    }

    /// Spawn the scheduler, let it run for `d`, stop it, and wait.
    async fn run_for(s: Scheduler, d: Duration) {
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let h = tokio::spawn(s.run(async move {
            let _ = rx.await;
        }));
        tokio::time::sleep(d).await;
        let _ = tx.send(());
        h.await.unwrap();
    }

    #[tokio::test]
    async fn interval_job_fires_repeatedly_on_the_grid() {
        let count = Arc::new(AtomicUsize::new(0));
        let c = count.clone();
        let s = Scheduler::new().job(
            "tick",
            Schedule::every(Duration::from_millis(100)),
            move || {
                let c = c.clone();
                async move {
                    c.fetch_add(1, Ordering::SeqCst);
                    Ok::<_, std::io::Error>(())
                }
            },
        );
        let stats = s.stats();
        run_for(s, Duration::from_millis(750)).await;
        let n = count.load(Ordering::SeqCst);
        assert!((4..=9).contains(&n), "expected ~7 runs, got {n}");
        assert_eq!(stats_of(&stats, "tick").failures, 0);
    }

    #[tokio::test]
    async fn run_on_start_fires_immediately() {
        let count = Arc::new(AtomicUsize::new(0));
        let c = count.clone();
        let s = Scheduler::new().job(
            "now",
            Schedule::every(Duration::from_secs(3600)).run_on_start(),
            move || {
                let c = c.clone();
                async move {
                    c.fetch_add(1, Ordering::SeqCst);
                    Ok::<_, std::io::Error>(())
                }
            },
        );
        run_for(s, Duration::from_millis(150)).await;
        assert_eq!(count.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn overlapping_ticks_are_skipped_never_stacked() {
        let (cur, max) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let (c, m) = (cur.clone(), max.clone());
        let s = Scheduler::new().job(
            "slow",
            Schedule::every(Duration::from_millis(80)),
            move || {
                let (c, m) = (c.clone(), m.clone());
                async move {
                    let now = c.fetch_add(1, Ordering::SeqCst) + 1;
                    m.fetch_max(now, Ordering::SeqCst);
                    tokio::time::sleep(Duration::from_millis(300)).await;
                    c.fetch_sub(1, Ordering::SeqCst);
                    Ok::<_, std::io::Error>(())
                }
            },
        );
        let stats = s.stats();
        run_for(s, Duration::from_millis(900)).await;
        assert_eq!(max.load(Ordering::SeqCst), 1, "runs must never overlap");
        assert!(stats_of(&stats, "slow").skipped_overlap >= 2);
    }

    #[tokio::test]
    async fn errors_and_panics_are_isolated_and_counted() {
        let healthy = Arc::new(AtomicUsize::new(0));
        let h = healthy.clone();
        let s = Scheduler::new()
            .job(
                "panics",
                Schedule::every(Duration::from_millis(100)),
                || async {
                    if true {
                        panic!("boom");
                    }
                    Ok::<_, std::io::Error>(())
                },
            )
            .job(
                "errors",
                Schedule::every(Duration::from_millis(100)),
                || async { Err::<(), _>(std::io::Error::other("nope")) },
            )
            .job(
                "healthy",
                Schedule::every(Duration::from_millis(100)),
                move || {
                    let h = h.clone();
                    async move {
                        h.fetch_add(1, Ordering::SeqCst);
                        Ok::<_, std::io::Error>(())
                    }
                },
            );
        let stats = s.stats();
        run_for(s, Duration::from_millis(600)).await;
        let (p, e) = (stats_of(&stats, "panics"), stats_of(&stats, "errors"));
        assert!(p.runs >= 3 && p.failures >= 3, "{p:?}");
        assert!(e.runs >= 3 && e.failures >= 3, "{e:?}");
        assert!(
            healthy.load(Ordering::SeqCst) >= 3,
            "healthy job must be unaffected"
        );
    }

    #[tokio::test]
    async fn hung_job_is_cancelled_and_later_ticks_still_run() {
        let s = Scheduler::new()
            .job_timeout(Duration::from_millis(120))
            .job(
                "hung",
                Schedule::every(Duration::from_millis(100)),
                || async {
                    tokio::time::sleep(Duration::from_secs(3600)).await;
                    Ok::<_, std::io::Error>(())
                },
            );
        let stats = s.stats();
        run_for(s, Duration::from_millis(900)).await;
        let st = stats_of(&stats, "hung");
        assert!(st.failures >= 2, "timeouts counted: {st:?}");
        assert!(st.runs >= 3, "ticks keep firing after a timeout: {st:?}");
    }

    #[tokio::test]
    async fn exclusive_runs_each_tick_on_exactly_one_scheduler() {
        let shared = Cache::in_memory();
        let total = Arc::new(AtomicUsize::new(0));
        let mk = |total: Arc<AtomicUsize>| {
            Scheduler::new().exclusive(shared.clone()).job(
                "once-per-tick",
                Schedule::every(Duration::from_millis(100)),
                move || {
                    let t = total.clone();
                    async move {
                        t.fetch_add(1, Ordering::SeqCst);
                        Ok::<_, std::io::Error>(())
                    }
                },
            )
        };
        let (a, b) = (mk(total.clone()), mk(total.clone()));
        let (sa, sb) = (a.stats(), b.stats());
        let (txa, rxa) = tokio::sync::oneshot::channel::<()>();
        let (txb, rxb) = tokio::sync::oneshot::channel::<()>();
        let ha = tokio::spawn(a.run(async move {
            let _ = rxa.await;
        }));
        let hb = tokio::spawn(b.run(async move {
            let _ = rxb.await;
        }));
        tokio::time::sleep(Duration::from_millis(850)).await;
        let _ = (txa.send(()), txb.send(()));
        let _ = tokio::join!(ha, hb);

        let (ra, rb) = (
            stats_of(&sa, "once-per-tick"),
            stats_of(&sb, "once-per-tick"),
        );
        let executed = total.load(Ordering::SeqCst) as u64;
        assert_eq!(executed, ra.runs + rb.runs);
        // Every tick is seen by both; exactly one runs it, the other skips.
        let skipped = ra.skipped_not_leader + rb.skipped_not_leader;
        assert!(executed >= 5, "ticks should have run: {executed}");
        assert!(
            skipped + 2 >= executed && executed + 2 >= skipped,
            "run {executed} vs skipped {skipped}"
        );
    }

    #[tokio::test]
    async fn shutdown_waits_for_in_flight_run_to_finish() {
        let done = Arc::new(AtomicBool::new(false));
        let d = done.clone();
        let s = Scheduler::new().job(
            "finishing",
            Schedule::every(Duration::from_secs(3600)).run_on_start(),
            move || {
                let d = d.clone();
                async move {
                    tokio::time::sleep(Duration::from_millis(300)).await;
                    d.store(true, Ordering::SeqCst);
                    Ok::<_, std::io::Error>(())
                }
            },
        );
        run_for(s, Duration::from_millis(50)).await; // returns only after the drain
        assert!(
            done.load(Ordering::SeqCst),
            "run() returned before the in-flight job finished"
        );
    }

    #[tokio::test]
    async fn shutdown_gives_up_after_the_grace_period() {
        let s = Scheduler::new()
            .shutdown_grace(Duration::from_millis(100))
            .job(
                "stuck",
                Schedule::every(Duration::from_secs(3600)).run_on_start(),
                || async {
                    tokio::time::sleep(Duration::from_secs(3600)).await;
                    Ok::<_, std::io::Error>(())
                },
            );
        let start = std::time::Instant::now();
        run_for(s, Duration::from_millis(50)).await;
        assert!(start.elapsed() < Duration::from_secs(2));
    }

    /// Cross-process exclusivity against real Redis: two schedulers with
    /// *independent* connections.
    ///
    /// ```text
    /// REDIS_URL=redis://localhost:6379 cargo test -p shacore-cron -- --ignored
    /// ```
    #[tokio::test]
    #[ignore = "requires a real Redis instance; REDIS_URL must be set"]
    async fn exclusive_works_across_independent_redis_connections() {
        let total = Arc::new(AtomicUsize::new(0));
        let name = format!("redis-once-{}", std::process::id());
        let mk = |cache: Cache, total: Arc<AtomicUsize>, name: String| {
            Scheduler::new().exclusive(cache).job(
                &name,
                Schedule::every(Duration::from_millis(200)),
                move || {
                    let t = total.clone();
                    async move {
                        t.fetch_add(1, Ordering::SeqCst);
                        Ok::<_, std::io::Error>(())
                    }
                },
            )
        };
        let a = mk(
            Cache::from_env("test").await.unwrap(),
            total.clone(),
            name.clone(),
        );
        let b = mk(
            Cache::from_env("test").await.unwrap(),
            total.clone(),
            name.clone(),
        );
        let (sa, sb) = (a.stats(), b.stats());
        let (txa, rxa) = tokio::sync::oneshot::channel::<()>();
        let (txb, rxb) = tokio::sync::oneshot::channel::<()>();
        let ha = tokio::spawn(a.run(async move {
            let _ = rxa.await;
        }));
        let hb = tokio::spawn(b.run(async move {
            let _ = rxb.await;
        }));
        tokio::time::sleep(Duration::from_millis(1700)).await;
        let _ = (txa.send(()), txb.send(()));
        let _ = tokio::join!(ha, hb);
        let (ra, rb) = (stats_of(&sa, &name), stats_of(&sb, &name));
        let executed = total.load(Ordering::SeqCst) as u64;
        let skipped = ra.skipped_not_leader + rb.skipped_not_leader;
        assert!(executed >= 5, "{executed}");
        assert!(
            skipped + 2 >= executed && executed + 2 >= skipped,
            "run {executed} vs skipped {skipped}"
        );
    }
}
