-- DUMMY migration (reference only). The `guests` service owns this table.
-- Passwords are NEVER stored: only an Argon2id hash of them.
CREATE TABLE guests (
    id            SERIAL PRIMARY KEY,
    email         TEXT NOT NULL UNIQUE,
    name          TEXT NOT NULL,
    role          TEXT NOT NULL DEFAULT 'guest' CHECK (role IN ('guest', 'staff')),
    password_hash TEXT NOT NULL
);

-- Sample row. The hash below is a placeholder; real hashes come from the app.
INSERT INTO guests (email, name, role, password_hash)
VALUES ('ada@example.com', 'Ada Lovelace', 'guest', '$argon2id$REPLACE_ME');
