pub mod cache;
pub mod catalog;
pub mod db;
pub mod downloader;
pub mod error;
pub mod models;
pub mod providers;

#[cfg(test)]
mod tests {
    use crate::db::Database;
    use crate::models::{AnimeSummary, WatchProgress};

    #[test]
    fn sqlite_roundtrip_anime_and_progress() {
        let db = Database::open_in_memory().unwrap();
        let anime = AnimeSummary {
            anime_key: "shiki:16498".to_string(),
            shikimori_id: Some(16498),
            mal_id: Some(16498),
            title_ru: "Атака титанов".to_string(),
            title_en: Some("Shingeki no Kyojin".to_string()),
            kind: Some("tv".to_string()),
            status: Some("released".to_string()),
            year: Some(2013),
            episodes_total: Some(25),
            score: Some(8.58),
            poster_url: None,
            genres: vec!["Экшен".to_string()],
            source_hint: Some("shikimori".to_string()),
        };
        db.upsert_anime(&anime, Some("Описание")).unwrap();
        let (loaded, desc) = db.get_anime("shiki:16498").unwrap().unwrap();
        assert_eq!(loaded.title_ru, "Атака титанов");
        assert_eq!(desc.as_deref(), Some("Описание"));

        let progress = WatchProgress {
            anime_key: "shiki:16498".to_string(),
            last_episode: 3.0,
            position_sec: 412.5,
            duration_sec: 1420.0,
            preferred_provider_id: Some("anilibria".to_string()),
            preferred_voiceover_id: Some("anilibria".to_string()),
            preferred_voiceover_name: Some("AniLibria".to_string()),
            preferred_quality: "1080p".to_string(),
            updated_at: 0,
        };
        db.save_watch_progress(&progress).unwrap();
        let loaded_p = db.get_watch_progress("shiki:16498").unwrap().unwrap();
        assert_eq!(loaded_p.last_episode, 3.0);
        assert_eq!(loaded_p.preferred_quality, "1080p");

        let configs = db.list_provider_configs().unwrap();
        assert!(configs.len() >= 4);
    }
}
