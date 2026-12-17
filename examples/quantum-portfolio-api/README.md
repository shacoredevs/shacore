# quantum-portfolio-api

A placeholder second service. It is named for a future VQE portfolio-optimization
endpoint backed by `shacore-corexx`, which is not wired up yet (corexx is unpublished and
not a facade feature). Today it registers no routes of its own and serves only the
built-in `GET /healthz` and `GET /readyz`.

Its purpose right now is to be a second binary in the workspace, so `shacore run` can
demonstrate running several services at once, each on its own port, with logs prefixed
per service:

```bash
shacore run     # from the workspace root
```

See [`GETTING_STARTED.md`](../../GETTING_STARTED.md) and
[`PROJECT_STRUCTURES.md`](../../PROJECT_STRUCTURES.md).

## License

Licensed under either of [Apache License, Version 2.0](../../LICENSE-APACHE) or
[MIT license](../../LICENSE-MIT) at your option.
