//! `tracing`-based telemetry initialization, shared by every shacore
//! service so logs and spans all show up in a consistent format,
//! regardless of which crate (api, cli, or infrastructure crates) emitted
//! them, and respect the standard `RUST_LOG` environment variable.

use crate::config::Environment;
use crate::error::ShacoreError;
use tracing_subscriber::layer::Layered;
use tracing_subscriber::{
    fmt, layer::SubscriberExt, util::SubscriberInitExt, EnvFilter, Layer, Registry,
};

/// How log lines are rendered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogFormat {
    /// Human-readable, one event per line. The default outside production.
    Pretty,
    /// One JSON object per line with the event's fields at the top level
    /// (plus `timestamp`, `level`, `target`, `span`). The default in
    /// production, where a log aggregator parses it.
    Json,
}

impl LogFormat {
    /// Decide the format from `SHACORE_LOG_FORMAT` (`json` or `pretty`) and
    /// the deployment environment: production defaults to JSON, everything
    /// else to pretty.
    ///
    /// # Errors
    ///
    /// [`ShacoreError::Config`] for any other `SHACORE_LOG_FORMAT` value,
    /// so a typo doesn't silently change what your aggregator receives.
    pub fn resolve(setting: Option<&str>, environment: Environment) -> Result<Self, ShacoreError> {
        match setting.map(str::trim).filter(|s| !s.is_empty()) {
            None => Ok(if environment == Environment::Production {
                LogFormat::Json
            } else {
                LogFormat::Pretty
            }),
            Some(s) if s.eq_ignore_ascii_case("json") => Ok(LogFormat::Json),
            Some(s) if s.eq_ignore_ascii_case("pretty") || s.eq_ignore_ascii_case("text") => {
                Ok(LogFormat::Pretty)
            }
            Some(other) => Err(ShacoreError::Config(format!(
                "invalid SHACORE_LOG_FORMAT `{other}`: expected `json` or `pretty`"
            ))),
        }
    }

    /// [`LogFormat::resolve`] from `SHACORE_LOG_FORMAT` and `SHACORE_ENV`.
    ///
    /// # Errors
    ///
    /// See [`LogFormat::resolve`].
    pub fn from_env() -> Result<Self, ShacoreError> {
        Self::resolve(
            std::env::var("SHACORE_LOG_FORMAT").ok().as_deref(),
            Environment::parse(std::env::var("SHACORE_ENV").ok().as_deref()),
        )
    }
}

type Base = Layered<EnvFilter, Registry>;

fn fmt_layer(format: LogFormat) -> Box<dyn Layer<Base> + Send + Sync> {
    match format {
        LogFormat::Pretty => fmt::layer().with_target(true).boxed(),
        LogFormat::Json => fmt::layer()
            .json()
            .flatten_event(true)
            .with_current_span(true)
            .with_span_list(false)
            .with_target(true)
            .boxed(),
    }
}

/// Initialize process-wide structured logging and tracing for a service
/// named `service_name`.
///
/// Call this once, near the very start of `main`, before doing anything
/// else that might emit a log or span — see
/// `shacore-cli`'s `main.rs` for a reference call site.
///
/// Log verbosity is controlled by the standard `RUST_LOG` environment
/// variable (e.g. `RUST_LOG=debug`, `RUST_LOG=shacore_api=trace,info`);
/// defaults to `info` if unset. The output format is JSON when
/// `SHACORE_ENV=production` and human-readable otherwise;
/// `SHACORE_LOG_FORMAT=json|pretty` overrides that (see [`LogFormat`]).
///
/// # Errors
///
/// Returns [`ShacoreError::Internal`] if a global tracing subscriber has
/// already been installed (e.g. `init` was called twice, or something
/// else in the process installed one first), or [`ShacoreError::Config`]
/// for an invalid `SHACORE_LOG_FORMAT`.
///
/// # Current status
///
/// Wires up structured console logging today. For OpenTelemetry OTLP
/// export (traces visible in Jaeger/Tempo/a vendor backend, not just
/// stdout), see [`init_with_otlp`] behind the `otel` Cargo feature.
///
/// # Examples
///
/// ```
/// shacore_core::telemetry::init("my-service").expect("telemetry init failed");
/// tracing::info!("this now goes to stdout, structured, tagged with a span");
/// ```
pub fn init(service_name: &str) -> Result<(), ShacoreError> {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));

    let format = LogFormat::from_env()?;

    tracing_subscriber::registry()
        .with(filter)
        .with(fmt_layer(format))
        .try_init()
        .map_err(|e| ShacoreError::Internal(format!("telemetry already initialized: {e}")))?;

    tracing::info!(service = service_name, "telemetry initialized");
    Ok(())
}

/// Initialize telemetry with both console logging *and* OpenTelemetry
/// OTLP trace export to `otlp_endpoint` (e.g. `http://localhost:4317` for
/// a local OTel Collector).
///
/// Only available with the `otel` Cargo feature enabled — pulls in the
/// `opentelemetry`/`opentelemetry-otlp`/`opentelemetry_sdk`/
/// `tracing-opentelemetry` crates, which are otherwise not part of this
/// crate's dependency graph at all.
///
/// # Errors
///
/// Returns [`ShacoreError::Config`] if the OTLP exporter can't be
/// installed (e.g. `otlp_endpoint` is malformed), or
/// [`ShacoreError::Internal`] if a global tracing subscriber was already
/// installed.
///
/// Must be called from within a Tokio runtime (the gRPC exporter builds
/// its channel lazily on it). Spans are batched and exported on a
/// background thread; the connection is made lazily, so an unreachable
/// collector does not fail startup — it only drops/retries exports.
///
/// # Verification status
///
/// Written against the `opentelemetry` 0.33 / `opentelemetry-otlp` 0.33 /
/// `tracing-opentelemetry` 0.34 sources and exercised by a unit test that
/// stands up a local TCP listener and checks the exporter connects to it.
/// It has **not** been run against a real OpenTelemetry Collector.
#[cfg(feature = "otel")]
pub fn init_with_otlp(service_name: &str, otlp_endpoint: &str) -> Result<(), ShacoreError> {
    use opentelemetry::trace::TracerProvider as _;
    use opentelemetry_otlp::WithExportConfig;

    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));

    let exporter = opentelemetry_otlp::SpanExporter::builder()
        .with_tonic()
        .with_endpoint(otlp_endpoint)
        .build()
        .map_err(|e| ShacoreError::Config(format!("failed to install OTLP exporter: {e}")))?;
    let provider = opentelemetry_sdk::trace::SdkTracerProvider::builder()
        .with_batch_exporter(exporter)
        .with_resource(
            opentelemetry_sdk::Resource::builder()
                .with_service_name(service_name.to_string())
                .build(),
        )
        .build();
    let tracer = provider.tracer(service_name.to_string());
    opentelemetry::global::set_tracer_provider(provider);

    let otel_layer = tracing_opentelemetry::layer().with_tracer(tracer);

    let format = LogFormat::from_env()?;

    tracing_subscriber::registry()
        .with(filter)
        .with(fmt_layer(format))
        .with(otel_layer)
        .try_init()
        .map_err(|e| ShacoreError::Internal(format!("telemetry already initialized: {e}")))?;

    tracing::info!(
        service = service_name,
        otlp_endpoint,
        "telemetry initialized with OTLP export"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn production_defaults_to_json_everything_else_pretty() {
        assert_eq!(
            LogFormat::resolve(None, Environment::Production).unwrap(),
            LogFormat::Json
        );
        assert_eq!(
            LogFormat::resolve(None, Environment::Development).unwrap(),
            LogFormat::Pretty
        );
        assert_eq!(
            LogFormat::resolve(None, Environment::Staging).unwrap(),
            LogFormat::Pretty
        );
    }

    #[test]
    fn explicit_setting_wins_and_typos_are_errors() {
        assert_eq!(
            LogFormat::resolve(Some("JSON"), Environment::Development).unwrap(),
            LogFormat::Json
        );
        assert_eq!(
            LogFormat::resolve(Some("pretty"), Environment::Production).unwrap(),
            LogFormat::Pretty
        );
        assert_eq!(
            LogFormat::resolve(Some(" "), Environment::Production).unwrap(),
            LogFormat::Json
        );
        let err = LogFormat::resolve(Some("jsno"), Environment::Production).unwrap_err();
        assert!(matches!(err, ShacoreError::Config(m) if m.contains("jsno")));
    }

    /// The JSON layer really emits one parseable object per event with the
    /// event's fields at the top level (what a log aggregator needs).
    #[test]
    fn json_layer_emits_flat_parseable_lines() {
        use std::io::Write;
        use std::sync::{Arc, Mutex};

        #[derive(Clone, Default)]
        struct Buf(Arc<Mutex<Vec<u8>>>);
        impl Write for Buf {
            fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(b);
                Ok(b.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        impl<'a> fmt::MakeWriter<'a> for Buf {
            type Writer = Buf;
            fn make_writer(&'a self) -> Buf {
                self.clone()
            }
        }

        let buf = Buf::default();
        let layer = fmt::layer()
            .json()
            .flatten_event(true)
            .with_current_span(true)
            .with_span_list(false)
            .with_target(true)
            .with_writer(buf.clone());
        let sub = tracing_subscriber::registry().with(layer);
        tracing::subscriber::with_default(sub, || {
            let span = tracing::info_span!("req", request_id = "abc");
            let _e = span.enter();
            tracing::info!(order_id = 42, "order placed");
        });
        let out = String::from_utf8(buf.0.lock().unwrap().clone()).unwrap();
        let v: serde_json::Value = serde_json::from_str(out.lines().next().unwrap()).unwrap();
        assert_eq!(v["level"], "INFO");
        assert_eq!(v["message"], "order placed");
        assert_eq!(v["order_id"], 42);
        assert_eq!(v["span"]["request_id"], "abc");
    }
}
