# shacore-cli

The `shacore` developer CLI: `shacore app create`, `shacore dev`, `shacore run`,
`shacore build`, `shacore sdk`, `shacore check`.

Install with:

```bash
cargo install shacore-cli
```

This drives local infrastructure emulation, the compile-time
macro/AST introspection pipeline that generates OpenAPI specs and client
SDKs.

## License

Licensed under either of [Apache License, Version 2.0](../LICENSE-APACHE)
or [MIT license](../LICENSE-MIT) at your option.

## `shacore sdk`

`shacore sdk [--lang typescript] [--out sdk] [--spec openapi.json]` builds the
current service, reads its OpenAPI spec and writes a dependency-free TypeScript
client to `<out>/client.ts`. With `--spec` it skips the build. TypeScript is the
only language so far.

## `shacore check`

`shacore check [path]` verifies that an application follows the layout rules of
[`SHACORE_APP_STRUCTURE.md`](../SHACORE_APP_STRUCTURE.md): valid and unique service names, no
nested services, services at the root (when alone), `services/<name>/` or
`services/<group>/<name>/`, and `shacore` used through the facade. It reads Cargo's own
metadata, exits non-zero on errors and is meant for CI.
