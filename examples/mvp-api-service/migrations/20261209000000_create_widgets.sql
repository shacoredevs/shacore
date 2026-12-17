-- Versioned schema for the widgets resource. Applied automatically at
-- startup by `Database::migrate` (see main.rs). `IF NOT EXISTS` keeps it
-- safe on databases created by earlier versions of this example, which
-- ran the same CREATE inline. NEVER edit a migration after it has been
-- applied anywhere: sqlx checksums each file and refuses to start. Add a
-- new, higher-numbered file instead.
CREATE TABLE IF NOT EXISTS widgets (
    id       SERIAL  PRIMARY KEY,
    name     TEXT    NOT NULL,
    quantity INTEGER NOT NULL
);
