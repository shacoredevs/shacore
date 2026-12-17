//! The async runtime behind `#[shacore::main]` and `#[shacore::test]`.
//!
//! Rust has no built-in way to run `async` code. Something has to drive
//! it, and in shacore that something is the [`tokio`] runtime. These two
//! functions build one and run a future to completion. You normally never
//! call them: the `#[shacore::main]` and `#[shacore::test]` attributes
//! generate the calls for you, which is why an application does not need
//! `tokio` in its own `Cargo.toml`.

use std::future::Future;

/// Build a multi-threaded runtime and run `future` to completion.
///
/// This is what `#[shacore::main]` expands to. Worker threads default to
/// the number of CPU cores; set `TOKIO_WORKER_THREADS` to override.
///
/// # Panics
///
/// Panics if the operating system refuses to create the runtime's threads
/// or I/O driver (practically: the process is out of resources at start-up).
pub fn block_on<F: Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("shacore: failed to start the async runtime")
        .block_on(future)
}

/// Build a single-threaded runtime and run `future` to completion. This is
/// what `#[shacore::test]` expands to; each test gets its own runtime so
/// tests cannot interfere with each other.
///
/// # Panics
///
/// Panics if the runtime cannot be created.
pub fn block_on_test<F: Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("shacore: failed to start the test runtime")
        .block_on(future)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_a_future_and_returns_its_output() {
        assert_eq!(block_on(async { 21 * 2 }), 42);
        assert_eq!(block_on_test(async { "ok" }), "ok");
    }

    #[test]
    fn timers_and_spawned_tasks_work() {
        let v = block_on(async {
            let h = tokio::spawn(async {
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
                7
            });
            h.await.unwrap()
        });
        assert_eq!(v, 7);
    }
}
