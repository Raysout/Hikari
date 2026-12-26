pub mod cache;
pub mod catalog;
pub mod db;
pub mod downloader;
pub mod error;
pub mod manga;
pub mod models;
pub mod providers;

#[cfg(test)]
mod tests {
    use crate::db::Database;
    use crate::manga::models::{MangaSummary, ReadingProgress};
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

    #[test]
    fn sqlite_roundtrip_manga_and_reading_progress() {
        let db = Database::open_in_memory().unwrap();
        let manga = MangaSummary {
            manga_key: "mangadex:test-uuid".to_string(),
            shikimori_id: None,
            mal_id: None,
            title_ru: "Берсерк".to_string(),
            title_en: Some("Berserk".to_string()),
            kind: Some("manga".to_string()),
            status: Some("ongoing".to_string()),
            year: Some(1989),
            chapters_total: Some(375),
            volumes_total: Some(42),
            score: Some(9.4),
            poster_url: Some("https://uploads.mangadex.org/covers/test/c.jpg".to_string()),
            genres: vec!["Action".to_string()],
            source_hint: Some("mangadex:test-uuid".to_string()),
        };
        db.upsert_manga(&manga, Some("Dark fantasy")).unwrap();
        let (loaded, syn) = db.get_manga("mangadex:test-uuid").unwrap().unwrap();
        assert_eq!(loaded.title_ru, "Берсерк");
        assert_eq!(syn.as_deref(), Some("Dark fantasy"));

        let prog = ReadingProgress {
            manga_key: "mangadex:test-uuid".to_string(),
            last_chapter: 12.5,
            last_volume: Some("2".to_string()),
            last_chapter_ref: Some("ch-12-5".to_string()),
            last_page: 7,
            total_pages: 20,
            scroll_pct: 0.35,
            preferred_provider_id: Some("mangadex".to_string()),
            preferred_group: Some("Team".to_string()),
            preferred_lang: Some("ru".to_string()),
            reading_mode: "rtl".to_string(),
            updated_at: 0,
        };
        db.save_reading_progress(&prog).unwrap();
        let loaded_p = db.get_reading_progress("mangadex:test-uuid").unwrap().unwrap();
        assert_eq!(loaded_p.last_chapter, 12.5);
        assert_eq!(loaded_p.last_page, 7);
        assert_eq!(loaded_p.reading_mode, "rtl");

        let history = db.list_manga_history(10).unwrap();
        assert_eq!(history.len(), 1);

        db.set_manga_favorite("mangadex:test-uuid", "reading", 12, Some(10))
            .unwrap();
        let favs = db.list_manga_favorites().unwrap();
        assert_eq!(favs.len(), 1);
        assert_eq!(favs[0].read_chapters, 12);

        let manga_providers = db.list_manga_provider_configs().unwrap();
        assert!(manga_providers.iter().any(|p| p.provider_id == "mangadex"));
        assert!(manga_providers.iter().any(|p| p.provider_id == "mangalib"));
        assert!(manga_providers.iter().any(|p| p.provider_id == "remanga"));

        let dl = crate::manga::models::MangaDownloadTask {
            id: "dl-1".to_string(),
            manga_key: "mangadex:test-uuid".to_string(),
            manga_title: "Берсерк".to_string(),
            provider_id: "mangadex".to_string(),
            chapter_ref: "ch-12-5".to_string(),
            chapter_num: 12.5,
            chapter_label: "12.5".to_string(),
            chapter_title: Some("Extra".to_string()),
            language: "ru".to_string(),
            dir_path: "/tmp/berserk_12_5".to_string(),
            status: crate::models::DownloadStatus::Queued,
            pages_downloaded: 0,
            pages_total: 20,
            error_message: None,
            created_at: 100,
            updated_at: 100,
        };
        db.insert_manga_download(&dl).unwrap();
        db.update_manga_download_state(
            "dl-1",
            crate::models::DownloadStatus::Completed,
            20,
            20,
            None,
        )
        .unwrap();
        let found = db.find_completed_manga_download("ch-12-5").unwrap();
        assert_eq!(found.as_deref(), Some("/tmp/berserk_12_5"));
        let removed = db.delete_manga_download("dl-1").unwrap();
        assert_eq!(removed.as_deref(), Some("/tmp/berserk_12_5"));
    }
}
