# shacore-macro

Proc macros: `#[shacore::api]` (auto-registers a route; **private unless `public`**, optionally `roles = [..]`), `#[shacore::auth]` (registers the app's auth handler), `#[shacore::service]`, `#[shacore::main]` / `#[shacore::test]` (runtime entry points, so apps need no direct tokio dependency) and `#[shacore::model]` (serde + schema derives).

## Example

```rust
#[shacore::api(method = GET, path = "/hello", public)]
async fn hello() -> &'static str { "hi" }
```

**Do not depend on this crate directly.** Generated code references `::shacore::api::...`, which only resolves in a crate that depends on the `shacore` facade.

Part of the [shacore](../../README.md) workspace; start with [`GETTING_STARTED.md`](../../GETTING_STARTED.md).

## License

Licensed under either of [Apache License, Version 2.0](../../LICENSE-APACHE) or [MIT license](../../LICENSE-MIT) at your option.
