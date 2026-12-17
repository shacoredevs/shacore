# shacore

A Rust-native, secure-by-default backend framework with infrastructure-from-code. See
[`ABOUT_SHACOREDEV.md`](../../ABOUT_SHACOREDEV.md) for the mission and values.

The facade: the one crate applications depend on. Re-exports `shacore-core` as `shacore::core`, `shacore-api` as `shacore::api` (feature `api`), the macros, and a `prelude`.

## Example

```toml
[dependencies]
shacore = { version = "0.1", features = ["api"] }
```

(Until published to crates.io, use a `path` or `git` dependency — see `GETTING_STARTED.md`.)

Part of the [shacore](../../README.md) workspace; start with [`GETTING_STARTED.md`](../../GETTING_STARTED.md).

## License

Licensed under either of [Apache License, Version 2.0](../../LICENSE-APACHE) or [MIT license](../../LICENSE-MIT) at your option.
