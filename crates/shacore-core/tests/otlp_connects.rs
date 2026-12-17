//! With the `otel` feature, `init_with_otlp` must actually ship spans to
//! the configured endpoint. We can't run a real collector here, so a bare
//! TCP listener stands in: if the exporter dials it after a span ends,
//! the pipeline (tracing → OpenTelemetry layer → batch processor → tonic
//! exporter) is wired end to end. Gated on the feature; run with
//! `cargo test -p shacore-core --features otel`.
#![cfg(feature = "otel")]

use std::time::Duration;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn spans_are_exported_to_the_configured_endpoint() {
    // Flush quickly instead of the 5 s default (read when the processor is built).
    std::env::set_var("OTEL_BSP_SCHEDULE_DELAY", "100");

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());

    shacore_core::telemetry::init_with_otlp("otlp-test", &endpoint).expect("init");
    {
        let span = tracing::info_span!("unit-of-work");
        let _guard = span.enter();
        tracing::info!("inside the span");
    }

    let accepted = tokio::time::timeout(Duration::from_secs(10), listener.accept()).await;
    assert!(accepted.is_ok(), "exporter never connected to {endpoint}");
}
