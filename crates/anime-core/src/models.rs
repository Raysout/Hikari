use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnimeSummary {
    pub anime_key: String,
    pub shikimori_id: Option<i64>,
    pub mal_id: Option<i64>,
    pub title_ru: String,
    pub title_en: Option<String>,
    pub kind: Option<String>,
    pub status: Option<String>,
    pub year: Option<i32>,
    pub episodes_total: Option<i32>,
    pub score: Option<f64>,
    pub poster_url: Option<String>,
    pub genres: Vec<String>,
    pub source_hint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnimeDetails {
    pub summary: AnimeSummary,
    pub synopsis: Option<String>,
    pub sources: Vec<ProviderSourceMatch>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderSourceMatch {
    pub provider_id: String,
    pub provider_name: String,
    pub provider_anime_id: String,
    pub title: String,
    #[serde(skip)]
    pub poster_url: Option<String>,
    pub voiceovers: Vec<VoiceoverOption>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceoverOption {
    pub id: String,
    pub name: String,
    pub kind: VoiceoverKind,
    pub episodes: Vec<EpisodeInfo>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VoiceoverKind {
    Dub,
    Sub,
    Raw,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EpisodeInfo {
    pub number: f64,
    pub title: Option<String>,
    pub episode_ref: String,
    pub preview_url: Option<String>,
    pub duration_sec: Option<i64>,
    pub opening: Option<SkipSegment>,
    pub ending: Option<SkipSegment>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkipSegment {
    pub start: i64,
    pub stop: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamOption {
    pub quality: String,
    pub height: u32,
    pub url: String,
    pub format: StreamFormat,
    pub headers: HashMap<String, String>,
    pub subtitles_url: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StreamFormat {
    Hls,
    Mp4,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchProgress {
    pub anime_key: String,
    pub last_episode: f64,
    pub position_sec: f64,
    pub duration_sec: f64,
    pub preferred_provider_id: Option<String>,
    pub preferred_voiceover_id: Option<String>,
    pub preferred_voiceover_name: Option<String>,
    pub preferred_quality: String,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub progress: WatchProgress,
    pub anime: Option<AnimeSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FavoriteEntry {
    pub anime_key: String,
    pub list_status: String,
    pub watched_episodes: i32,
    pub user_score: Option<i32>,
    pub synced_shiki: bool,
    pub updated_at: i64,
    pub anime: Option<AnimeSummary>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DownloadStatus {
    Queued,
    Downloading,
    Paused,
    Completed,
    Failed,
    Cancelled,
}

impl DownloadStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Downloading => "downloading",
            Self::Paused => "paused",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn parse_status(s: &str) -> Self {
        match s {
            "downloading" => Self::Downloading,
            "paused" => Self::Paused,
            "completed" => Self::Completed,
            "failed" => Self::Failed,
            "cancelled" => Self::Cancelled,
            _ => Self::Queued,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadTask {
    pub id: String,
    pub anime_key: String,
    pub anime_title: String,
    pub episode_num: f64,
    pub episode_title: Option<String>,
    pub provider_id: String,
    pub voiceover_id: String,
    pub voiceover_name: String,
    pub quality: String,
    pub stream_url: String,
    pub headers: HashMap<String, String>,
    pub file_path: String,
    pub status: DownloadStatus,
    pub progress_pct: f64,
    pub bytes_downloaded: i64,
    pub total_bytes: Option<i64>,
    pub error_message: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderConfig {
    pub provider_id: String,
    pub display_name: String,
    pub enabled: bool,
    pub priority: i32,
    pub base_url: Option<String>,
    pub api_token: Option<String>,
}

fn default_lang() -> String {
    "ru".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub mpv_cache_mb: u32,
    pub hwdec: String,
    pub download_dir: String,
    pub max_concurrent_downloads: u32,
    pub pip_opacity: f64,
    pub auto_skip_opening: bool,
    #[serde(default = "default_lang")]
    pub language: String,
    #[serde(default = "default_lang")]
    pub title_language: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            mpv_cache_mb: 64,
            hwdec: "auto-safe".to_string(),
            download_dir: String::new(),
            max_concurrent_downloads: 2,
            pip_opacity: 0.95,
            auto_skip_opening: false,
            language: default_lang(),
            title_language: default_lang(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShikimoriAuthInfo {
    pub user_id: Option<i64>,
    pub nickname: Option<String>,
    pub avatar_url: Option<String>,
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: i64,
}
