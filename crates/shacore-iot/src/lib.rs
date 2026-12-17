//! shacore-iot: edge, embedded, IoT and robotics primitives — MQTT/CoAP lightweight
//! handlers. Keep `no_std`-compatible where possible — avoid pulling `tokio` into this
//! crate's default path.
//!
//! **Status: scaffold.** Planned: device-to-cloud protocols, telemetry, OTA update
//! patterns, and shared types with cloud services. See `ABOUT_SHACOREDEV.md`.
pub mod protocol;
