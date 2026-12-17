//! Subcommand implementations, one module per `shacore` subcommand.

/// `shacore app create` — scaffold a new app or a new service.
pub mod app;

/// `shacore dev` — local dev server with emulated infrastructure.
pub mod dev;

/// `shacore run` — build and run every service in the workspace.
pub mod run;

/// `shacore build` — compiles the app and generates infra manifests.
pub mod build;

/// `shacore sdk` — generates OpenAPI specs and typed client SDKs.
pub mod sdk;

/// `shacore deploy` / `shacore auth` — talks to shacore-cloud's control plane.
pub mod cloud;

/// `shacore check` — verifies the app layout rules of `SHACORE_APP_STRUCTURE.md`.
pub mod check;
