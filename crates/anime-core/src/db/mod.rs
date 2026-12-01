use crate::error::Result;
use crate::models::{
    AnimeSummary, AppSettings, DownloadStatus, DownloadTask, FavoriteEntry, HistoryEntry,
    ProviderConfig, ShikimoriAuthInfo, WatchProgress,
};
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

const INIT_SQL: &str = include_str!("../../migrations/0001_init.sql");

pub fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        conn.execute_batch(INIT_SQL)?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.seed_default_providers()?;
        Ok(db)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch(INIT_SQL)?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.seed_default_providers()?;
        Ok(db)
    }

    fn seed_default_providers(&self) -> Result<()> {
        let defaults = [
            ("anilibria", "AniLibria / AniLiberty", 1, 10, Some("https://anilibria.top/api/v1")),
            ("yummyanime", "YummyAnime", 1, 15, Some("https://api.yani.tv")),
            ("animevost", "AnimeVost", 1, 20, Some("https://api.animevost.org/v1")),
            ("animelib", "AnimeLib", 1, 25, Some("https://api.lib.social/api")),
            ("animego", "AnimeGO (Kodik / Aniboom)", 1, 30, Some("https://animego.org")),
            ("kodik", "Kodik (все озвучки)", 1, 40, Some("https://kodik-api.com")),
        ];
        let ts = now_unix();
        let conn = self.conn.lock().expect("db mutex poisoned");
        for (id, name, enabled, prio, url) in defaults {
            conn.execute(
                "INSERT OR IGNORE INTO providers_config (provider_id, display_name, enabled, priority, base_url, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![id, name, enabled, prio, url, ts],
            )?;
        }
        Ok(())
    }

    pub fn upsert_anime(&self, anime: &AnimeSummary, synopsis: Option<&str>) -> Result<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let genres_json = serde_json::to_string(&anime.genres)?;
        let ts = now_unix();
        conn.execute(
            "INSERT INTO anime_cache (
                anime_key, shikimori_id, mal_id, title_ru, title_en, kind, status,
                year, episodes_total, score, poster_url, synopsis, genres_json, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
             ON CONFLICT(anime_key) DO UPDATE SET
                shikimori_id = COALESCE(excluded.shikimori_id, anime_cache.shikimori_id),
                mal_id = COALESCE(excluded.mal_id, anime_cache.mal_id),
                title_ru = excluded.title_ru,
                title_en = COALESCE(excluded.title_en, anime_cache.title_en),
                kind = COALESCE(excluded.kind, anime_cache.kind),
                status = COALESCE(excluded.status, anime_cache.status),
                year = COALESCE(excluded.year, anime_cache.year),
                episodes_total = COALESCE(excluded.episodes_total, anime_cache.episodes_total),
                score = COALESCE(excluded.score, anime_cache.score),
                poster_url = COALESCE(excluded.poster_url, anime_cache.poster_url),
                synopsis = COALESCE(excluded.synopsis, anime_cache.synopsis),
                genres_json = excluded.genres_json,
                updated_at = excluded.updated_at",
            params![
                anime.anime_key,
                anime.shikimori_id,
                anime.mal_id,
                anime.title_ru,
                anime.title_en,
                anime.kind,
                anime.status,
                anime.year,
                anime.episodes_total,
                anime.score,
                anime.poster_url,
                synopsis,
                genres_json,
                ts,
            ],
        )?;
        Ok(())
    }

    pub fn get_anime(&self, anime_key: &str) -> Result<Option<(AnimeSummary, Option<String>)>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let row = conn
            .query_row(
                "SELECT anime_key, shikimori_id, mal_id, title_ru, title_en, kind, status,
                        year, episodes_total, score, poster_url, synopsis, genres_json
                 FROM anime_cache WHERE anime_key = ?1",
                params![anime_key],
                |r| {
                    let genres_str: String = r.get(12)?;
                    let genres: Vec<String> = serde_json::from_str(&genres_str).unwrap_or_default();
                    Ok((
                        AnimeSummary {
                            anime_key: r.get(0)?,
                            shikimori_id: r.get(1)?,
                            mal_id: r.get(2)?,
                            title_ru: r.get(3)?,
                            title_en: r.get(4)?,
                            kind: r.get(5)?,
                            status: r.get(6)?,
                            year: r.get(7)?,
                            episodes_total: r.get(8)?,
                            score: r.get(9)?,
                            poster_url: r
                                .get::<_, Option<String>>(10)?
                                .filter(|p| !p.contains("missing_")),
                            genres,
                            source_hint: None,
                        },
                        r.get(11)?,
                    ))
                },
            )
            .optional()?;
        Ok(row)
    }

    pub fn save_watch_progress(&self, p: &WatchProgress) -> Result<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let ts = now_unix();
        conn.execute(
            "INSERT INTO watch_progress (
                anime_key, last_episode, position_sec, duration_sec,
                preferred_provider_id, preferred_voiceover_id, preferred_voiceover_name,
                preferred_quality, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(anime_key) DO UPDATE SET
                last_episode = excluded.last_episode,
                position_sec = excluded.position_sec,
                duration_sec = excluded.duration_sec,
                preferred_provider_id = COALESCE(excluded.preferred_provider_id, watch_progress.preferred_provider_id),
                preferred_voiceover_id = COALESCE(excluded.preferred_voiceover_id, watch_progress.preferred_voiceover_id),
                preferred_voiceover_name = COALESCE(excluded.preferred_voiceover_name, watch_progress.preferred_voiceover_name),
                preferred_quality = excluded.preferred_quality,
                updated_at = excluded.updated_at",
            params![
                p.anime_key,
                p.last_episode,
                p.position_sec,
                p.duration_sec,
                p.preferred_provider_id,
                p.preferred_voiceover_id,
                p.preferred_voiceover_name,
                p.preferred_quality,
                ts,
            ],
        )?;
        Ok(())
    }

    pub fn get_watch_progress(&self, anime_key: &str) -> Result<Option<WatchProgress>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let row = conn
            .query_row(
                "SELECT anime_key, last_episode, position_sec, duration_sec,
                        preferred_provider_id, preferred_voiceover_id, preferred_voiceover_name,
                        preferred_quality, updated_at
                 FROM watch_progress WHERE anime_key = ?1",
                params![anime_key],
                |r| {
                    Ok(WatchProgress {
                        anime_key: r.get(0)?,
                        last_episode: r.get(1)?,
                        position_sec: r.get(2)?,
                        duration_sec: r.get(3)?,
                        preferred_provider_id: r.get(4)?,
                        preferred_voiceover_id: r.get(5)?,
                        preferred_voiceover_name: r.get(6)?,
                        preferred_quality: r.get::<_, Option<String>>(7)?.unwrap_or_else(|| "1080p".to_string()),
                        updated_at: r.get(8)?,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    pub fn list_history(&self, limit: i64) -> Result<Vec<HistoryEntry>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT wp.anime_key, wp.last_episode, wp.position_sec, wp.duration_sec,
                    wp.preferred_provider_id, wp.preferred_voiceover_id, wp.preferred_voiceover_name,
                    wp.preferred_quality, wp.updated_at,
                    ac.shikimori_id, ac.mal_id, ac.title_ru, ac.title_en, ac.kind, ac.status,
                    ac.year, ac.episodes_total, ac.score, ac.poster_url, ac.genres_json
             FROM watch_progress wp
             LEFT JOIN anime_cache ac ON ac.anime_key = wp.anime_key
             ORDER BY wp.updated_at DESC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit], |r| {
            let progress = WatchProgress {
                anime_key: r.get(0)?,
                last_episode: r.get(1)?,
                position_sec: r.get(2)?,
                duration_sec: r.get(3)?,
                preferred_provider_id: r.get(4)?,
                preferred_voiceover_id: r.get(5)?,
                preferred_voiceover_name: r.get(6)?,
                preferred_quality: r
                    .get::<_, Option<String>>(7)?
                    .unwrap_or_else(|| "1080p".to_string()),
                updated_at: r.get(8)?,
            };
            let title_ru: Option<String> = r.get(11)?;
            let anime = title_ru.map(|title_ru| {
                let genres_str: String = r.get::<_, Option<String>>(19).unwrap_or_default().unwrap_or_else(|| "[]".into());
                let genres = serde_json::from_str(&genres_str).unwrap_or_default();
                AnimeSummary {
                    anime_key: progress.anime_key.clone(),
                    shikimori_id: r.get(9).unwrap_or(None),
                    mal_id: r.get(10).unwrap_or(None),
                    title_ru,
                    title_en: r.get(12).unwrap_or(None),
                    kind: r.get(13).unwrap_or(None),
                    status: r.get(14).unwrap_or(None),
                    year: r.get(15).unwrap_or(None),
                    episodes_total: r.get(16).unwrap_or(None),
                    score: r.get(17).unwrap_or(None),
                    poster_url: r
                        .get::<_, Option<String>>(18)
                        .unwrap_or(None)
                        .filter(|p| !p.contains("missing_")),
                    genres,
                    source_hint: None,
                }
            });
            Ok(HistoryEntry { progress, anime })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn set_favorite(
        &self,
        anime_key: &str,
        list_status: &str,
        watched_episodes: i32,
        user_score: Option<i32>,
    ) -> Result<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let ts = now_unix();
        conn.execute(
            "INSERT INTO favorites (anime_key, list_status, watched_episodes, user_score, synced_shiki, updated_at)
             VALUES (?1, ?2, ?3, ?4, 0, ?5)
             ON CONFLICT(anime_key) DO UPDATE SET
                list_status = excluded.list_status,
                watched_episodes = excluded.watched_episodes,
                user_score = COALESCE(excluded.user_score, favorites.user_score),
                updated_at = excluded.updated_at",
            params![anime_key, list_status, watched_episodes, user_score, ts],
        )?;
        Ok(())
    }

    pub fn list_favorites(&self) -> Result<Vec<FavoriteEntry>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT f.anime_key, f.list_status, f.watched_episodes, f.user_score, f.synced_shiki, f.updated_at,
                    ac.shikimori_id, ac.mal_id, ac.title_ru, ac.title_en, ac.kind, ac.status,
                    ac.year, ac.episodes_total, ac.score, ac.poster_url, ac.genres_json
             FROM favorites f
             LEFT JOIN anime_cache ac ON ac.anime_key = f.anime_key
             ORDER BY f.updated_at DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            let anime_key: String = r.get(0)?;
            let title_ru: Option<String> = r.get(8)?;
            let anime = title_ru.map(|title_ru| {
                let genres_str: String = r.get::<_, Option<String>>(16).unwrap_or_default().unwrap_or_else(|| "[]".into());
                AnimeSummary {
                    anime_key: anime_key.clone(),
                    shikimori_id: r.get(6).unwrap_or(None),
                    mal_id: r.get(7).unwrap_or(None),
                    title_ru,
                    title_en: r.get(9).unwrap_or(None),
                    kind: r.get(10).unwrap_or(None),
                    status: r.get(11).unwrap_or(None),
                    year: r.get(12).unwrap_or(None),
                    episodes_total: r.get(13).unwrap_or(None),
                    score: r.get(14).unwrap_or(None),
                    poster_url: r
                        .get::<_, Option<String>>(15)
                        .unwrap_or(None)
                        .filter(|p| !p.contains("missing_")),
                    genres: serde_json::from_str(&genres_str).unwrap_or_default(),
                    source_hint: None,
                }
            });
            Ok(FavoriteEntry {
                anime_key,
                list_status: r.get(1)?,
                watched_episodes: r.get(2)?,
                user_score: r.get(3)?,
                synced_shiki: r.get::<_, i64>(4)? != 0,
                updated_at: r.get(5)?,
                anime,
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn remove_favorite(&self, anime_key: &str) -> Result<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute("DELETE FROM favorites WHERE anime_key = ?1", params![anime_key])?;
        Ok(())
    }

    pub fn insert_download(&self, task: &DownloadTask) -> Result<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let headers_json = serde_json::to_string(&task.headers)?;
        conn.execute(
            "INSERT INTO downloads (
                id, anime_key, anime_title, episode_num, episode_title,
                provider_id, voiceover_id, voiceover_name, quality, stream_url,
                headers_json, file_path, status, progress_pct, bytes_downloaded,
                total_bytes, error_message, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)",
            params![
                task.id,
                task.anime_key,
                task.anime_title,
                task.episode_num,
                task.episode_title,
                task.provider_id,
                task.voiceover_id,
                task.voiceover_name,
                task.quality,
                task.stream_url,
                headers_json,
                task.file_path,
                task.status.as_str(),
                task.progress_pct,
                task.bytes_downloaded,
                task.total_bytes,
                task.error_message,
                task.created_at,
                task.updated_at,
            ],
        )?;
        Ok(())
    }

    pub fn update_download_state(
        &self,
        id: &str,
        status: DownloadStatus,
        progress_pct: f64,
        bytes_downloaded: i64,
        total_bytes: Option<i64>,
        error_message: Option<&str>,
    ) -> Result<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let ts = now_unix();
        conn.execute(
            "UPDATE downloads SET
                status = ?2,
                progress_pct = ?3,
                bytes_downloaded = ?4,
                total_bytes = COALESCE(?5, total_bytes),
                error_message = ?6,
                updated_at = ?7
             WHERE id = ?1",
            params![
                id,
                status.as_str(),
                progress_pct,
                bytes_downloaded,
                total_bytes,
                error_message,
                ts,
            ],
        )?;
        Ok(())
    }

    pub fn list_downloads(&self) -> Result<Vec<DownloadTask>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, anime_key, anime_title, episode_num, episode_title,
                    provider_id, voiceover_id, voiceover_name, quality, stream_url,
                    headers_json, file_path, status, progress_pct, bytes_downloaded,
                    total_bytes, error_message, created_at, updated_at
             FROM downloads
             ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map([], Self::map_download_row)?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn find_completed_download(
        &self,
        anime_key: &str,
        episode_num: f64,
        voiceover_id: Option<&str>,
    ) -> Result<Option<DownloadTask>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, anime_key, anime_title, episode_num, episode_title,
                    provider_id, voiceover_id, voiceover_name, quality, stream_url,
                    headers_json, file_path, status, progress_pct, bytes_downloaded,
                    total_bytes, error_message, created_at, updated_at
             FROM downloads
             WHERE anime_key = ?1 AND ABS(episode_num - ?2) < 0.001 AND status = 'completed'
             ORDER BY updated_at DESC",
        )?;
        let rows = stmt
            .query_map(params![anime_key, episode_num], Self::map_download_row)?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        if let Some(vid) = voiceover_id {
            if let Some(exact) = rows.iter().find(|d| d.voiceover_id == vid && Path::new(&d.file_path).exists()) {
                return Ok(Some(exact.clone()));
            }
        }
        Ok(rows.into_iter().find(|d| Path::new(&d.file_path).exists()))
    }

    pub fn delete_download(&self, id: &str) -> Result<Option<String>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let path: Option<String> = conn
            .query_row("SELECT file_path FROM downloads WHERE id = ?1", params![id], |r| r.get(0))
            .optional()?;
        conn.execute("DELETE FROM downloads WHERE id = ?1", params![id])?;
        Ok(path)
    }

    fn map_download_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<DownloadTask> {
        let headers_str: String = r.get(10)?;
        let headers: HashMap<String, String> = serde_json::from_str(&headers_str).unwrap_or_default();
        let status_str: String = r.get(12)?;
        Ok(DownloadTask {
            id: r.get(0)?,
            anime_key: r.get(1)?,
            anime_title: r.get(2)?,
            episode_num: r.get(3)?,
            episode_title: r.get(4)?,
            provider_id: r.get(5)?,
            voiceover_id: r.get(6)?,
            voiceover_name: r.get(7)?,
            quality: r.get(8)?,
            stream_url: r.get(9)?,
            headers,
            file_path: r.get(11)?,
            status: DownloadStatus::parse_status(&status_str),
            progress_pct: r.get(13)?,
            bytes_downloaded: r.get(14)?,
            total_bytes: r.get(15)?,
            error_message: r.get(16)?,
            created_at: r.get(17)?,
            updated_at: r.get(18)?,
        })
    }

    pub fn list_provider_configs(&self) -> Result<Vec<ProviderConfig>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT provider_id, display_name, enabled, priority, base_url, api_token
             FROM providers_config
             ORDER BY priority ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(ProviderConfig {
                provider_id: r.get(0)?,
                display_name: r.get(1)?,
                enabled: r.get::<_, i64>(2)? != 0,
                priority: r.get(3)?,
                base_url: r.get(4)?,
                api_token: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn update_provider_config(&self, cfg: &ProviderConfig) -> Result<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let ts = now_unix();
        conn.execute(
            "INSERT INTO providers_config (provider_id, display_name, enabled, priority, base_url, api_token, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(provider_id) DO UPDATE SET
                display_name = excluded.display_name,
                enabled = excluded.enabled,
                priority = excluded.priority,
                base_url = excluded.base_url,
                api_token = excluded.api_token,
                updated_at = excluded.updated_at",
            params![
                cfg.provider_id,
                cfg.display_name,
                if cfg.enabled { 1 } else { 0 },
                cfg.priority,
                cfg.base_url,
                cfg.api_token,
                ts,
            ],
        )?;
        Ok(())
    }

    pub fn get_settings(&self) -> Result<AppSettings> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let json_opt: Option<String> = conn
            .query_row(
                "SELECT value_json FROM app_settings WHERE key = 'app_settings'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(json) = json_opt {
            if let Ok(settings) = serde_json::from_str::<AppSettings>(&json) {
                return Ok(settings);
            }
        }
        Ok(AppSettings::default())
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let ts = now_unix();
        let json = serde_json::to_string(settings)?;
        conn.execute(
            "INSERT INTO app_settings (key, value_json, updated_at)
             VALUES ('app_settings', ?1, ?2)
             ON CONFLICT(key) DO UPDATE SET
                value_json = excluded.value_json,
                updated_at = excluded.updated_at",
            params![json, ts],
        )?;
        Ok(())
    }

    pub fn save_shiki_auth(&self, auth: &ShikimoriAuthInfo) -> Result<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let ts = now_unix();
        conn.execute(
            "INSERT INTO shikimori_auth (id, user_id, nickname, avatar_url, access_token, refresh_token, expires_at, updated_at)
             VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(id) DO UPDATE SET
                user_id = excluded.user_id,
                nickname = excluded.nickname,
                avatar_url = excluded.avatar_url,
                access_token = excluded.access_token,
                refresh_token = excluded.refresh_token,
                expires_at = excluded.expires_at,
                updated_at = excluded.updated_at",
            params![
                auth.user_id,
                auth.nickname,
                auth.avatar_url,
                auth.access_token,
                auth.refresh_token,
                auth.expires_at,
                ts,
            ],
        )?;
        Ok(())
    }

    pub fn get_shiki_auth(&self) -> Result<Option<ShikimoriAuthInfo>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let row = conn
            .query_row(
                "SELECT user_id, nickname, avatar_url, access_token, refresh_token, expires_at
                 FROM shikimori_auth WHERE id = 1",
                [],
                |r| {
                    Ok(ShikimoriAuthInfo {
                        user_id: r.get(0)?,
                        nickname: r.get(1)?,
                        avatar_url: r.get(2)?,
                        access_token: r.get(3)?,
                        refresh_token: r.get(4)?,
                        expires_at: r.get(5)?,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    pub fn clear_shiki_auth(&self) -> Result<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute("DELETE FROM shikimori_auth WHERE id = 1", [])?;
        Ok(())
    }
}
