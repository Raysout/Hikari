-- Initial SQLite schema for AnimeWatchingApp

PRAGMA foreign_keys = ON;
PRAGMA journal_mode = WAL;

-- Кэш метаданных аниме (Shikimori или первичные данные провайдера)
CREATE TABLE IF NOT EXISTS anime_cache (
    anime_key       TEXT PRIMARY KEY,               -- например "shiki:16498" или "anilibria:10323"
    shikimori_id    INTEGER UNIQUE,
    mal_id          INTEGER,
    title_ru        TEXT NOT NULL,
    title_en        TEXT,
    title_orig      TEXT,
    kind            TEXT,                           -- tv, movie, ova, ona, special
    status          TEXT,                           -- ongoing, released, anons
    year            INTEGER,
    episodes_total  INTEGER,
    score           REAL,
    poster_url      TEXT,
    poster_local    TEXT,                           -- путь в дисковом LRU-кэше
    synopsis        TEXT,
    genres_json     TEXT NOT NULL DEFAULT '[]',
    updated_at      INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_anime_cache_shiki ON anime_cache(shikimori_id);
CREATE INDEX IF NOT EXISTS idx_anime_cache_title ON anime_cache(title_ru);

-- Сопоставление единого тайтла с конкретным сайтом/источником
CREATE TABLE IF NOT EXISTS provider_mappings (
    id                  INTEGER PRIMARY KEY AUTOINCREMENT,
    anime_key           TEXT NOT NULL,
    provider_id         TEXT NOT NULL,              -- "anilibria", "animego", "kodik"
    provider_anime_id   TEXT NOT NULL,
    provider_url        TEXT,
    match_confidence    REAL NOT NULL DEFAULT 1.0,
    updated_at          INTEGER NOT NULL,
    UNIQUE(anime_key, provider_id),
    FOREIGN KEY(anime_key) REFERENCES anime_cache(anime_key) ON DELETE CASCADE
);

-- Прогресс просмотра и предпочтения озвучки/качества на каждый тайтл
CREATE TABLE IF NOT EXISTS watch_progress (
    anime_key               TEXT PRIMARY KEY,
    last_episode            REAL NOT NULL DEFAULT 1, -- поддержка дробных спешлов вроде 12.5
    position_sec            REAL NOT NULL DEFAULT 0,
    duration_sec            REAL NOT NULL DEFAULT 0,
    preferred_provider_id   TEXT,
    preferred_voiceover_id  TEXT,
    preferred_voiceover_name TEXT,
    preferred_quality       TEXT DEFAULT '1080p',
    updated_at              INTEGER NOT NULL
);

-- Локальное избранное и пользовательские списки
CREATE TABLE IF NOT EXISTS favorites (
    anime_key       TEXT PRIMARY KEY,
    list_status     TEXT NOT NULL DEFAULT 'watching', -- watching, planned, completed, on_hold, dropped
    watched_episodes INTEGER NOT NULL DEFAULT 0,
    user_score      INTEGER,
    synced_shiki    INTEGER NOT NULL DEFAULT 0,
    updated_at      INTEGER NOT NULL
);

-- Очередь и библиотека скачанных серий (для офлайн-просмотра)
CREATE TABLE IF NOT EXISTS downloads (
    id              TEXT PRIMARY KEY,               -- UUID
    anime_key       TEXT NOT NULL,
    anime_title     TEXT NOT NULL,
    episode_num     REAL NOT NULL,
    episode_title   TEXT,
    provider_id     TEXT NOT NULL,
    voiceover_id    TEXT NOT NULL,
    voiceover_name  TEXT NOT NULL,
    quality         TEXT NOT NULL,
    stream_url      TEXT NOT NULL,
    headers_json    TEXT NOT NULL DEFAULT '{}',
    file_path       TEXT NOT NULL,
    status          TEXT NOT NULL DEFAULT 'queued', -- queued, downloading, paused, completed, failed, cancelled
    progress_pct    REAL NOT NULL DEFAULT 0,
    bytes_downloaded INTEGER NOT NULL DEFAULT 0,
    total_bytes     INTEGER,
    error_message   TEXT,
    created_at      INTEGER NOT NULL,
    updated_at      INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_downloads_lookup
    ON downloads(anime_key, episode_num, status);

-- Конфигурация источников (выборка источников пользователем)
CREATE TABLE IF NOT EXISTS providers_config (
    provider_id     TEXT PRIMARY KEY,
    display_name    TEXT NOT NULL,
    enabled         INTEGER NOT NULL DEFAULT 1,
    priority        INTEGER NOT NULL DEFAULT 100,
    base_url        TEXT,                           -- переопределение зеркала
    api_token       TEXT,                           -- опциональный токен (например, для Kodik)
    updated_at      INTEGER NOT NULL
);

-- Локальная авторизация Shikimori OAuth2
CREATE TABLE IF NOT EXISTS shikimori_auth (
    id              INTEGER PRIMARY KEY CHECK (id = 1),
    user_id         INTEGER,
    nickname        TEXT,
    avatar_url      TEXT,
    access_token    TEXT NOT NULL,
    refresh_token   TEXT NOT NULL,
    expires_at      INTEGER NOT NULL,
    updated_at      INTEGER NOT NULL
);

-- Ключ-значение настроек приложения (лимиты mpv, папка загрузок, PiP, хоткеи)
CREATE TABLE IF NOT EXISTS app_settings (
    key             TEXT PRIMARY KEY,
    value_json      TEXT NOT NULL,
    updated_at      INTEGER NOT NULL
);
