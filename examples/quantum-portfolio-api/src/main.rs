//! Reference service demonstrating `shacore::api`.
//!
//! The VQE portfolio-optimization angle this example is named for isn't
//! wired up yet — see `Cargo.toml` in this directory for why
//! (`shacore-corexx` isn't publishable/enabled as a facade feature yet).
//! For now this is functionally identical to `mvp-api-service`; treat it
//! as the placeholder for where that integration lands once `corexx` is
//! ready.
use shacore::prelude::*;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    shacore::core::telemetry::init("quantum-portfolio-api")?;
    let ctx = Context::from_env("quantum-portfolio-api")?;
    // TODO: expose an endpoint that calls shacore::corexx::qubo::solve_qubo()
    // once the `corexx` feature is re-enabled (see Cargo.toml).
    shacore::api::engine::serve(ctx.clone(), ctx.config().bind_addr).await?;
    Ok(())
}
