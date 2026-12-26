use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MangaSummary {
    pub manga_key: String,
    pub shikimori_id: Option<i64>,
    pub mal_id: Option<i64>,
    pub title_ru: String,
    pub title_en: Option<String>,
    pub kind: Option<String>,
    pub status: Option<String>,
    pub year: Option<i32>,
    pub chapters_total: Option<i32>,
    pub volumes_total: Option<i32>,
    pub score: Option<f64>,
    pub poster_url: Option<String>,
    pub genres: Vec<String>,
    pub source_hint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MangaDetails {
    pub summary: MangaSummary,
    pub synopsis: Option<String>,
    pub sources: Vec<MangaProviderSourceMatch>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MangaProviderSourceMatch {
    pub provider_id: String,
    pub provider_name: String,
    pub provider_manga_id: String,
    pub title: String,
    pub chapters: Vec<ChapterInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterInfo {
    pub id: String,
    pub volume: Option<String>,
    pub chapter: f64,
    pub chapter_label: String,
    pub title: Option<String>,
    pub language: String,
    pub scanlation_group: Option<String>,
    pub pages_count: Option<i32>,
    pub published_at: Option<String>,
    pub chapter_ref: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MangaPage {
    pub index: usize,
    pub url: String,
    pub headers: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadingProgress {
    pub manga_key: String,
    pub last_chapter: f64,
    pub last_volume: Option<String>,
    pub last_chapter_ref: Option<String>,
    pub last_page: i32,
    pub total_pages: i32,
    pub scroll_pct: f64,
    pub preferred_provider_id: Option<String>,
    pub preferred_group: Option<String>,
    pub preferred_lang: Option<String>,
    pub reading_mode: String,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MangaHistoryEntry {
    pub progress: ReadingProgress,
    pub manga: Option<MangaSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MangaFavoriteEntry {
    pub manga_key: String,
    pub list_status: String,
    pub read_chapters: i32,
    pub user_score: Option<i32>,
    pub synced_shiki: bool,
    pub updated_at: i64,
    pub manga: Option<MangaSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MangaDownloadTask {
    pub id: String,
    pub manga_key: String,
    pub manga_title: String,
    pub provider_id: String,
    pub chapter_ref: String,
    pub chapter_num: f64,
    pub chapter_label: String,
    pub chapter_title: Option<String>,
    pub language: String,
    pub dir_path: String,
    pub status: crate::models::DownloadStatus,
    pub pages_downloaded: i32,
    pub pages_total: i32,
    pub error_message: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}
