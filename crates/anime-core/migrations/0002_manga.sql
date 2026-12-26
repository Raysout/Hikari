-- Manga support schema (v2)

CREATE TABLE IF NOT EXISTS manga_cache (
    manga_key       TEXT PRIMARY KEY,               -- e.g. "mangadex:<uuid>" or "shiki-manga:<id>"
    shikimori_id    INTEGER,
    mal_id          INTEGER,
    title_ru        TEXT NOT NULL,
    title_en        TEXT,
    kind            TEXT,                           -- manga, manhwa, manhua, one_shot
    status          TEXT,                           -- ongoing, completed, hiatus, cancelled
    year            INTEGER,
    chapters_total  INTEGER,
    volumes_total   INTEGER,
    score           REAL,
    poster_url      TEXT,
    synopsis        TEXT,
    genres_json     TEXT NOT NULL DEFAULT '[]',
    updated_at      INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_manga_cache_shiki ON manga_cache(shikimori_id);
CREATE INDEX IF NOT EXISTS idx_manga_cache_title ON manga_cache(title_ru);

CREATE TABLE IF NOT EXISTS manga_provider_mappings (
    id                  INTEGER PRIMARY KEY AUTOINCREMENT,
    manga_key           TEXT NOT NULL,
    provider_id         TEXT NOT NULL,
    provider_manga_id   TEXT NOT NULL,
    provider_url        TEXT,
    match_confidence    REAL NOT NULL DEFAULT 1.0,
    updated_at          INTEGER NOT NULL,
    UNIQUE(manga_key, provider_id),
    FOREIGN KEY(manga_key) REFERENCES manga_cache(manga_key) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS reading_progress (
    manga_key               TEXT PRIMARY KEY,
    last_chapter            REAL NOT NULL DEFAULT 1,
    last_volume             TEXT,
    last_chapter_ref        TEXT,
    last_page               INTEGER NOT NULL DEFAULT 0,
    total_pages             INTEGER NOT NULL DEFAULT 0,
    scroll_pct              REAL NOT NULL DEFAULT 0,
    preferred_provider_id   TEXT,
    preferred_group         TEXT,
    preferred_lang          TEXT,
    reading_mode            TEXT NOT NULL DEFAULT 'webtoon',
    updated_at              INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS manga_favorites (
    manga_key       TEXT PRIMARY KEY,
    list_status     TEXT NOT NULL DEFAULT 'reading', -- reading, planned, completed, on_hold, dropped
    read_chapters   INTEGER NOT NULL DEFAULT 0,
    user_score      INTEGER,
    synced_shiki    INTEGER NOT NULL DEFAULT 0,
    updated_at      INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS manga_providers_config (
    provider_id     TEXT PRIMARY KEY,
    display_name    TEXT NOT NULL,
    enabled         INTEGER NOT NULL DEFAULT 1,
    priority        INTEGER NOT NULL DEFAULT 100,
    base_url        TEXT,
    api_token       TEXT,
    updated_at      INTEGER NOT NULL
);
