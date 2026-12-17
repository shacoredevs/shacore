# catalog (commerce group, port 8302)

Products, pictures and stock.

| Route | Who | What |
| --- | --- | --- |
| `GET /products`, `GET /products/:id` | public | Browse (list is cached: Redis if `REDIS_URL` is set, memory otherwise) |
| `POST /products`, `PATCH /products/:id` | admin, manager | Create / change |
| `DELETE /products/:id` | admin | Delete |
| `PUT /products/:id/image` | admin, manager | Upload a PNG/JPEG (raw body, max 1 MiB) |
| `GET /products/:id/image` | public | Download the picture |
| `POST /internal/products/:id/reserve`, `.../release` | service | Take / return stock (used by `orders`) |
| `GET /internal/products/summary` | service | Counts for the dashboard |

* Pictures are checked by their first bytes (SVG is refused: it can carry scripts) and stored under a key the server builds (`products/<id>.png`), so user input never becomes a file path. Stored in `uploads/` locally; set `SHACORE_STORAGE` for the cloud (placeholders only in `.env.example`).
* Reserving stock checks and changes in one transaction, so two orders cannot take the last item.
* Code map: `state.rs` (shared handles) · `models.rs` · `routes/{browse,manage,images,internal}.rs`.
