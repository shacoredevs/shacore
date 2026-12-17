-- DUMMY migration (reference only). The `rooms` service owns this table;
-- no other service reads or writes it directly, they call the rooms API.
CREATE TABLE rooms (
    id          SERIAL PRIMARY KEY,
    number      TEXT    NOT NULL UNIQUE,
    kind        TEXT    NOT NULL CHECK (kind IN ('single', 'double', 'suite')),
    price_cents INTEGER NOT NULL CHECK (price_cents > 0),
    capacity    SMALLINT NOT NULL CHECK (capacity BETWEEN 1 AND 8),
    active      BOOLEAN NOT NULL DEFAULT TRUE
);

INSERT INTO rooms (number, kind, price_cents, capacity, active) VALUES
  ('101', 'single',  8900, 1, TRUE),
  ('201', 'double', 13900, 2, TRUE),
  ('301', 'suite',  28900, 4, TRUE);
