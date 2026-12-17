-- DUMMY migration (reference only). The `accounts` service owns this table.
-- Passwords are NEVER stored: only an Argon2id hash of them.
CREATE TABLE users (
    id            SERIAL PRIMARY KEY,
    email         TEXT NOT NULL UNIQUE,
    name          TEXT NOT NULL,
    role          TEXT NOT NULL DEFAULT 'customer' CHECK (role IN ('admin', 'manager', 'customer')),
    password_hash TEXT NOT NULL
);

-- Sample row. The hash is a placeholder; real hashes come from the app.
INSERT INTO users (email, name, role, password_hash)
VALUES ('customer@example.com', 'Cora Customer', 'customer', '$argon2id$REPLACE_ME');
