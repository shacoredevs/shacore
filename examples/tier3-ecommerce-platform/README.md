# Tier 3 example: e-commerce platform (grouped microservices)

A small online shop split into **five services in groups**. This is the
"Tier 3" layout of [`SHACORE_APP_STRUCTURE.md`](../../SHACORE_APP_STRUCTURE.md).
Start with [`app.toml`](app.toml): the one-page overview of the whole app.

```
tier3-ecommerce-platform/
├── app.toml                 overview: services, ports, roles
├── Cargo.toml               workspace (each group listed explicitly)
├── run-all.sh               starts everything locally
├── scripts/smoke.sh         ~85 checks through the gateway
├── shared/shop-common/      shared code: tokens + roles, JSON store, cache choice, settings
└── services/
    ├── gateway/                 :8300  the ONLY public service
    ├── identity/accounts/       :8301  register, login, roles
    ├── commerce/catalog/        :8302  products, pictures, stock
    ├── commerce/orders/         :8303  checkout, order status
    └── backoffice/dashboard/    :8304  staff numbers, scheduled refresh
```

Every service folder has the same shape: a short `src/main.rs`, then
`config.rs`, `auth.rs`, `models.rs` and a `routes/` folder; plus `config/`
(settings), `.env.example` (placeholder secrets), `data/seed/` (sample data),
`db/` + `migrations/` (DUMMY SQL) and a `README.md`.

## Run it

```bash
./run-all.sh          # terminal 1
scripts/smoke.sh      # terminal 2: ends with ALL OK
```

Demo logins (sample data only): `admin@example-shop.com` / `ChangeMe-Admin-1`,
`manager@example-shop.com` / `ChangeMe-Manager-1`, `customer@example.com` / `ChangeMe-Customer-1`.

```bash
curl http://127.0.0.1:8300/products
TOKEN=$(curl -s -H 'content-type: application/json' \
  -d '{"email":"customer@example.com","password":"ChangeMe-Customer-1"}' \
  http://127.0.0.1:8300/auth/login | sed -E 's/.*"access_token":"([^"]+)".*/\1/')
curl -H "Authorization: Bearer $TOKEN" -H 'content-type: application/json' \
  -d '{"items":[{"product_id":1,"quantity":2}]}' http://127.0.0.1:8300/orders
```

Optional: `export REDIS_URL=redis://127.0.0.1:6379` before `./run-all.sh` to use Redis for the product cache and the dashboard.

## Security map

| Concern | Where |
| --- | --- |
| Private by default; `public` is opt-in; `roles = [...]` narrows | every `#[shacore::api(...)]` |
| Passwords hashed (Argon2id), no user enumeration | `accounts/routes/session.rs` |
| Cookie session (`HttpOnly`, `SameSite=Strict`, `Secure`) **or** bearer token | `shop-common/src/auth.rs` |
| CSRF (signed double-submit + Origin check) | gateway, `shop-common/src/config.rs` |
| CORS allowlist | gateway `config/*.toml` |
| Rate limit, body limit, security headers | gateway (per visitor), every service |
| Gateway allowlist; `/internal` never exposed | `gateway/src/proxy.rs` |
| Service-to-service: short-lived `service` token, `/internal/*` only | `shop-common` `service_token`, catalog/orders `routes/internal.rs` |
| Prices, totals and ids decided by the server, never the client | `orders/routes/place.rs` |
| Stock changes are atomic | `catalog/routes/internal.rs` |
| Upload validation by content, server-built storage keys | `catalog/routes/images.rs` |
| Secrets only in environment variables | `.env.example` files hold placeholders |

**Deployment note:** the internal services trust the gateway. Run them on a
private network (or bind them to `127.0.0.1`) so only the gateway can reach
them; they would otherwise accept a session cookie without the gateway's CSRF check.

## Check the layout

```bash
shacore check
```
