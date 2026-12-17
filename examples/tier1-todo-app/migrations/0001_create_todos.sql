-- DUMMY migration (reference only; the example reads data/todos.json).
-- A migration is a numbered SQL file that changes the database schema.
-- shacore-sqldb applies them in order and never re-applies one.

CREATE TABLE todos (
    id              SERIAL PRIMARY KEY,
    title           TEXT        NOT NULL CHECK (length(title) BETWEEN 1 AND 200),
    done            BOOLEAN     NOT NULL DEFAULT FALSE,
    created_at_unix BIGINT      NOT NULL
);

-- Sample rows, the same ones as data/seed/todos.json.
INSERT INTO todos (title, done, created_at_unix) VALUES
  ('Read the shacore app structure guide', TRUE,  1765000000),
  ('Run this todo app',                    FALSE, 1765000100),
  ('Add my own route',                     FALSE, 1765000200);
