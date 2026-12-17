# gateway (port 8300): the public front door

The only service meant to face the internet. It applies the edge protections once, then forwards to the internal services.

* **CORS**: only `cors_origins` from `config/*.toml` may call it from a browser.
* **CSRF**: cookie sessions require a signed `X-CSRF-Token` header and an allowed `Origin` on `POST/PUT/PATCH/DELETE`. Bearer-token callers are exempt. Needs `SHACORE_CSRF_SECRET` (the gateway refuses to start without it).
* **Rate limit** per visitor, **body size limit**, security headers.
* **Allowlist routing**: the `[[routes]]` table in `config/default.toml` is the only way in. `/internal/...` is never forwarded; `..`, `%2e`, `%2f` tricks are refused (see `src/proxy.rs` and its tests).
* Only a few headers pass in each direction; redirects are never followed.

Code map: `main.rs` · `config.rs` (settings + routing rules) · `proxy.rs` (forwarding).
