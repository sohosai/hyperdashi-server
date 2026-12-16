-- BIGSERIAL does not generate keys on SQLite. Preserve explicit IDs, then
-- assign unused integer keys to rows created without an ID.
CREATE TABLE cable_colors_new (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name VARCHAR(100) NOT NULL UNIQUE,
    hex_code VARCHAR(7),
    description TEXT,
    created_at TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP,
    updated_at TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP
);

INSERT INTO cable_colors_new (id, name, hex_code, description, created_at, updated_at)
SELECT id, name, hex_code, description, created_at, updated_at
FROM cable_colors ORDER BY id IS NULL, rowid;

DROP TABLE cable_colors;
ALTER TABLE cable_colors_new RENAME TO cable_colors;
