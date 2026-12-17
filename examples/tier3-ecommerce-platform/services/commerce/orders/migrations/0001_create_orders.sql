-- DUMMY migration (reference only). The `orders` service owns these tables.
-- customer_id and product_id point at OTHER services' data, so there are no
-- foreign keys to them: each service owns its own database.
CREATE TABLE orders (
    id          SERIAL PRIMARY KEY,
    customer_id INTEGER NOT NULL,
    status      TEXT NOT NULL DEFAULT 'pending'
                CHECK (status IN ('pending', 'paid', 'shipped', 'delivered', 'cancelled')),
    total_cents BIGINT NOT NULL
);

-- The name and price are COPIED from the catalog when the order is placed,
-- so later price changes never rewrite history.
CREATE TABLE order_items (
    order_id         INTEGER NOT NULL REFERENCES orders(id),
    product_id       INTEGER NOT NULL,
    name             TEXT NOT NULL,
    unit_price_cents INTEGER NOT NULL,
    quantity         INTEGER NOT NULL CHECK (quantity > 0)
);

INSERT INTO orders (customer_id, status, total_cents) VALUES (3, 'delivered', 3700);
INSERT INTO order_items VALUES (1, 1, 'Enamel camp mug', 1200, 1), (1, 2, 'Canvas tote bag', 2500, 1);
