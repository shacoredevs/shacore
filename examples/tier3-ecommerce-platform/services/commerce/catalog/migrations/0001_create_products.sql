-- DUMMY migration (reference only). The `catalog` service owns this table.
-- Money is stored in CENTS as an integer (floating point is not exact).
CREATE TABLE products (
    id          SERIAL PRIMARY KEY,
    sku         TEXT NOT NULL UNIQUE,
    name        TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    price_cents INTEGER NOT NULL CHECK (price_cents >= 0),
    stock       INTEGER NOT NULL CHECK (stock >= 0),
    active      BOOLEAN NOT NULL DEFAULT TRUE,
    image       TEXT            -- key of the picture in object storage
);

INSERT INTO products (sku, name, description, price_cents, stock)
VALUES ('MUG-001', 'Enamel camp mug', '350 ml, chip resistant.', 1200, 80);
