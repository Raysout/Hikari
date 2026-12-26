-- Manga offline downloads schema (v3)

CREATE TABLE IF NOT EXISTS manga_downloads (
    id                TEXT PRIMARY KEY,
    manga_key         TEXT NOT NULL,
    manga_title       TEXT NOT NULL,
    provider_id       TEXT NOT NULL,
    chapter_ref       TEXT NOT NULL,
    chapter_num       REAL NOT NULL,
    chapter_label     TEXT NOT NULL,
    chapter_title     TEXT,
    language          TEXT NOT NULL DEFAULT 'ru',
    dir_path          TEXT NOT NULL,
    status            TEXT NOT NULL DEFAULT 'queued', -- queued, downloading, completed, failed, cancelled
    pages_downloaded  INTEGER NOT NULL DEFAULT 0,
    pages_total       INTEGER NOT NULL DEFAULT 0,
    error_message     TEXT,
    created_at        INTEGER NOT NULL,
    updated_at        INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_manga_downloads_lookup
    ON manga_downloads(chapter_ref, status);
