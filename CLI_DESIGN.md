# shacore-cli command design

This records the design decisions behind `shacore app create`, `shacore dev`,
`shacore run`, `shacore build`, `shacore sdk`, and `shacore check` — the
commands implemented in `shacore-cli` — and which of Encore's CLI commands
are deliberately out of scope.

## Explicitly out of scope, and why

Encore's CLI (`app`, `auth`, `build`, `check`, `config`, `daemon`, `db`,
`exec`, `gen`, `kubernetes`, `llm-rules`, `logs`, `mcp`, `namespace`,
`rand`, `run`, `secret`, `telemetry`, `test`, `version`) is the product of
a company with a cloud control plane and a background daemon behind it.
Shacore has neither. Mapping each command onto what it would actually
require:

| Encore command | Why it is out of scope in `shacore-cli` |
| --- | --- |
| `secret` | No hosted secrets backend — secrets come from environment variables and your platform secret manager |
| `db` | Database migrations and pools live in application code (`shacore-sqldb` / `sqlx`), not a CLI control plane |
| `namespace` | Multi-tenant hosted namespaces are not part of the model |
| `kubernetes configure` | Cluster provisioning is out of scope (use `k8s/` with `kustomize`/`kubectl`) |
| `daemon` | No persistent background daemon — commands call Cargo and Docker directly |
| `logs --env=prod` | No hosted deployment environment to stream logs from |
| `mcp` | Out of scope |
| `telemetry` (CLI usage reporting) | No CLI usage telemetry |
| `test` | Run `cargo test` directly |
| `gen client` | Covered by `shacore sdk` (TypeScript client; see `GETTING_STARTED.md`) |

None of these get stub subcommands added to the CLI's `clap` enum either —
an empty `shacore secret set` that prints "not implemented" is worse than
no `secret` command at all, because it looks finished from `--help` output
while doing nothing.

## In scope: `check`

`shacore check [path]` runs `cargo metadata --no-deps` and verifies the layout rules of
`SHACORE_APP_STRUCTURE.md` (service names, duplicates, nesting, `services/<group>/<name>`
placement, facade-only dependencies). Cargo is the single source of truth, so there is no
shacore project manifest to keep in sync. It exits non-zero on errors, for CI. It deliberately
does not judge data ownership or call graphs; see the guide.

## In scope: `app create`, `dev`, `run`, `build`, `sdk`

### `shacore app create <name>`

Names must be valid service names (`shacore_core::naming`), so a fresh scaffold passes `shacore check`. The scaffold uses `#[shacore::main]` and `shacore::Result`, depends only on `shacore`, and its sample route is `public` (routes are private by default).

Directly operationalizes the two project shapes from `PROJECT_STRUCTURES.md`:

- Run outside any existing Cargo workspace: scaffolds a brand-new
  microservices workspace — root `Cargo.toml` with `[workspace]`, and the
  first service at `services/<name>/`.
- Run from inside an existing shacore workspace (detected by walking up
  for a `Cargo.toml` containing `[workspace]`): scaffolds a new service at
  `services/<name>/` and adds it to the workspace's `members`.

Both cases produce a service identical in shape to `examples/mvp-api-service`
in this very repo — that example is the literal template being copied.

### `shacore dev` vs `shacore run` — a deliberate split, not a 1:1 copy of Encore

Encore's `run` does both infra provisioning *and* running the app,
invisibly, via its daemon. Shacore doesn't have (or want, for now) a
daemon doing invisible things — the project's own local-dev story is
already an explicit `docker-compose.yml` a developer can read and edit.
Splitting the two commands preserves that transparency:

- **`shacore dev`** — infra only. Runs `docker compose up -d` for the
  workspace's declared infra (Postgres, Redis). Useful on its own when a
  developer wants to run *one* service manually under a debugger while
  infra runs in the background.
- **`shacore run`** — the day-to-day command. Calls `dev`'s infra
  bring-up, then builds and runs *every* service binary in the workspace
  concurrently, with each service's logs prefixed by its own name so one
  terminal stays readable with several services running.

### `shacore run`'s actual mechanism

1. `cargo build --workspace --message-format=json` — reusing the exact
   pattern `shacore build` already uses for introspection, extended to
   `--workspace` instead of the current package.
2. Every `bin` target produced is treated as a service to run. **Current
   scoping limitation, stated plainly**: this doesn't yet distinguish a
   shacore-based service binary from some other unrelated binary crate
   that happens to live in the same workspace — it runs everything. Fine
   for the common case (a workspace dedicated to shacore services, per
   `PROJECT_STRUCTURES.md`); revisit with real dependency-graph filtering
   if mixed-purpose workspaces turn out to be common.
3. Each service is spawned with a distinct `SHACORE_BIND_ADDR` (auto-
   incrementing from a base port) injected into its environment — this
   works today with zero new code in `shacore-core`, because `Context::
   from_env` already reads exactly that variable. The one thing this
   *does* require: services should call `Context::from_env` and use
   `ctx.config().bind_addr` rather than hardcoding a port. The reference
   example in this repo (`examples/mvp-api-service`) does this.
4. Ctrl-C is forwarded to every child process, and `run` waits for all of
   them to exit before returning — no orphaned processes left behind.

`shacore run` focuses on the core "run everything, see the logs" workflow and
does not include file-watching restarts (`--watch`) or a local dashboard UI.

### `shacore build` and `shacore sdk`

`shacore build` runs single-package introspection and writes `openapi.json`
for the current service; `shacore sdk` turns that spec into a typed
TypeScript client (`client.ts`). Use the root `Dockerfile` directly for
container image builds (`docker build --build-arg PACKAGE=<service> ...`).
