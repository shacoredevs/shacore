//! shacore-cloud: cloud engineering and cloud operations — a git-push-to-provision
//! control plane. Connects deploys to infra manifests, telemetry, tracing, and secret
//! management.
//!
//! **Status: scaffold.** Planned: derive deployment manifests from the metadata
//! `shacore-macro` collects, then `shacore deploy`, with agent-assisted operations that
//! keep a human in the approval loop. See `CLOUD.md` and `ABOUT_SHACOREDEV.md`.
pub mod manifests;
