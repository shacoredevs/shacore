# dashboard (backoffice group, port 8304)

Numbers for staff.

| Route | Who | What |
| --- | --- | --- |
| `GET /dashboard/summary` | admin, manager | Latest cached numbers |
| `POST /dashboard/refresh` | admin | Rebuild now |

A **scheduled job** (`shacore-cron`) rebuilds the summary every `refresh_every_secs` seconds by calling `orders` and `catalog`, and keeps it in the cache. With Redis, `.exclusive(cache)` makes only one replica run each refresh. Needs `SHACORE_SERVICE_ORDERS_URL` and `SHACORE_SERVICE_CATALOG_URL`.
