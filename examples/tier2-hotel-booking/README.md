# Tier 2 example: hotel booking (one directory per service)

A small hotel booking app split into **three services**. This is the
"Tier 2" layout from [`SHACORE_APP_STRUCTURE.md`](../../SHACORE_APP_STRUCTURE.md):
each service is its own package under `services/`, and code they share lives
in `shared/`.

```
tier2-hotel-booking/
├── app.toml                overview of the whole app (services, ports, roles)
├── Cargo.toml              workspace: lists services/* and shared/*
├── run-all.sh              starts all three services locally
├── scripts/smoke.sh        walks through the whole flow with curl
├── shared/hotel-common/    code used by every service (JWT roles, JSON store, settings)
└── services/
    ├── rooms/      :8201   browse rooms (public); add/change rooms (staff only)
    ├── guests/     :8202   register, log in, profile; list guests (staff only)
    └── bookings/   :8203   book, view, cancel; asks `rooms` for the price
```

Each service folder has the same shape, so once you understand one you know all:

| Path | What it is |
| --- | --- |
| `src/main.rs` | Only starts the service (a few lines). |
| `src/config.rs`, `src/auth.rs` | Settings and "who is calling?". |
| `src/models.rs` | Data shapes and validation rules. |
| `src/routes/*.rs` | The endpoints, grouped by purpose. |
| `config/default.toml`, `production.toml` | App settings (no secrets). |
| `.env.example` | Placeholder environment variables (copy, never commit real values). |
| `data/seed/*.json` | Sample data, copied to `data/<name>.json` on first start. |
| `db/setup.sql`, `migrations/` | DUMMY SQL showing the same data in a real database. The services use the JSON files, so you do not need a database to run the demo. |

## Run it

```bash
./run-all.sh            # terminal 1: starts rooms, guests, bookings
scripts/smoke.sh        # terminal 2: ~30 checks, ends with ALL OK
```

Demo accounts (sample data only, change before any real use):
`staff@example-hotel.com` / `ChangeMe-Staff-1` and `ada@example.com` / `ChangeMe-Guest-1`.

Try it by hand:

```bash
curl http://127.0.0.1:8201/rooms                      # public
TOKEN=$(curl -s -H 'content-type: application/json' \
  -d '{"email":"ada@example.com","password":"ChangeMe-Guest-1"}' \
  http://127.0.0.1:8202/login | sed -E 's/.*"access_token":"([^"]+)".*/\1/')
curl -H "Authorization: Bearer $TOKEN" -H 'content-type: application/json' \
  -d '{"room_id":2,"check_in":"2032-06-10","check_out":"2032-06-13"}' \
  http://127.0.0.1:8203/bookings
```

## Ideas to notice in the code

* **Private by default.** A route with no `public` needs a signed-in caller.
  `roles = ["staff"]` narrows it further (403 for everyone else).
* **One secret, many services.** `guests` signs tokens; `rooms` and `bookings`
  verify them. All read `SHACORE_JWT_SECRET`.
* **Never trust the client for money or identity.** `bookings` takes the price
  from the `rooms` service (via `ServiceClient`) and the guest id from the
  token, not from the request body.
* **No race conditions on dates.** The overlap check and the insert happen in
  one `JsonStore::transact` call.
* **Passwords** are hashed with Argon2id, never returned by the API, and the
  login route answers identically for unknown emails and wrong passwords.
* The app's `Cargo.toml` files list **only `shacore`** (plus the local shared
  crate). No tokio, serde or anyhow.

## Check the layout

```bash
shacore check     # verifies this folder follows the structure guide
```
