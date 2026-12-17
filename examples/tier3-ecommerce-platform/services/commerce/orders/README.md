# orders (commerce group, port 8303)

Turns a shopping list into an order.

| Route | Who | What |
| --- | --- | --- |
| `POST /orders` | customer | Place an order. Send only product ids and quantities |
| `GET /orders`, `GET /orders/:id` | signed in | Your orders (staff: everyone's). Others' orders are 404 |
| `POST /orders/:id/cancel` | owner (pending) / staff (pending, paid) | Cancel and return stock |
| `PATCH /orders/:id/status` | admin, manager | pending → paid → shipped → delivered |
| `GET /internal/orders/summary` | service | Numbers for the dashboard |

How an order is placed (`routes/place.rs`): validate shape → read each real price from `catalog` (via `ServiceClient`) → reserve stock → save. If saving fails, the stock is released. The total is computed on the server; any price the client sends is ignored.

Needs `SHACORE_SERVICE_CATALOG_URL`. No real payment exists in this example: staff mark orders paid.
