# shacore-core

The shared kernel: `Context` (app name, config, graceful-shutdown signal), `Config` (bind address, log level, environment, read from `SHACORE_*` variables), `ShacoreError`, and tracing/OpenTelemetry setup.

## Example

```rust
use shacore_core::{context::Context, telemetry};

telemetry::init("my-service").unwrap();
let ctx = Context::from_env("my-service").unwrap();
println!("binding {}", ctx.config().bind_addr);
```

Usually consumed through the `shacore` facade (`shacore::core`).

Part of the [shacore](../../README.md) workspace; start with [`GETTING_STARTED.md`](../../GETTING_STARTED.md).

## License

Licensed under either of [Apache License, Version 2.0](../../LICENSE-APACHE) or [MIT license](../../LICENSE-MIT) at your option.

## Also here

- `appconfig`: typed per-environment app config (`config/*.toml` + `APP_*` env), errors never echo values.
- `log`: the `tracing` macros re-exported; JSON log output in production (`SHACORE_LOG_FORMAT`).
