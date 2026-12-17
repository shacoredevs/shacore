//! The HTTP routes of the `rooms` service, split by who may call them.
//! Splitting into files keeps `main.rs` (and each file) short.

pub mod browse;
pub mod manage;
