#[cfg(not(any(target_os = "android", target_os = "ios")))]
use crate::desktop::{PipController, PipStatus};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use crate::discord_rpc::{DiscordController, DiscordPresencePayload};
use anime_core::catalog::shikimori::ShikimoriClient;
use anime_core::db::Database;
use anime_core::downloader::{DownloadManager, ProgressCallback};
use anime_core::manga::downloader::{
    list_local_chapter_pages, MangaDownloadManager, MangaProgressCallback,
};
use anime_core::manga::image_cache::MangaImageProxy;
use anime_core::manga::models::{
    MangaDetails, MangaDownloadTask, MangaFavoriteEntry, MangaHistoryEntry, MangaPage,
    MangaSummary, ReadingProgress,
};
use anime_core::manga::providers::MangaProviderRegistry;
use anime_core::models::{
    AnimeDetails, AnimeSummary, AppSettings, DownloadTask, FavoriteEntry, HistoryEntry,
    ProviderConfig, ShikimoriAuthInfo, StreamFormat, StreamOption, WatchProgress,
};
use anime_core::providers::ProviderRegistry;
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};

#[cfg(any(target_os = "android", target_os = "ios"))]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PipStatus {
    pub is_pip: bool,
    pub click_through: bool,
}

#[cfg(any(target_os = "android", target_os = "ios"))]
#[allow(dead_code)]
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscordPresencePayload {
    pub client_id: String,
    pub details: String,
    pub state: Option<String>,
    pub large_image_url: Option<String>,
    pub large_text: Option<String>,
    pub small_text: Option<String>,
    pub start_timestamp_ms: Option<i64>,
    pub end_timestamp_ms: Option<i64>,
    pub button_label: Option<String>,
    pub button_url: Option<String>,
    pub watching: bool,
    pub show_title_in_status: bool,
    #[serde(default)]
    pub mal_id: Option<i64>,
    #[serde(default)]
    pub shikimori_id: Option<i64>,
    #[serde(default)]
    pub title_en: Option<String>,
    #[serde(default)]
    pub title_ru: Option<String>,
}

pub struct AppState {
    pub db: Database,
    pub shiki: ShikimoriClient,
    pub providers: ProviderRegistry,
    pub manga_providers: MangaProviderRegistry,
    pub manga_images: MangaImageProxy,
    pub manga_downloader: MangaDownloadManager,
    pub downloader: DownloadManager,
    pub default_download_dir: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamsResponse {
    pub local_file_path: Option<String>,
    pub streams: Vec<StreamOption>,
}

#[tauri::command]
pub async fn fetch_catalog(
    state: State<'_, AppState>,
    query: Option<String>,
    order: Option<String>,
    page: Option<u32>,
    source_mode: Option<String>,
) -> Result<Vec<AnimeSummary>, String> {
    let page = page.unwrap_or(1);
    let order = order.unwrap_or_else(|| "popularity".to_string());
    let mode = source_mode.unwrap_or_else(|| "shikimori".to_string());

    if mode == "providers" {
        let configs = state.db.list_provider_configs().map_err(|e| e.to_string())?;
        if let Some(q) = query.as_deref().map(str::trim).filter(|q| !q.is_empty()) {
            if page > 1 {
                return Ok(vec![]);
            }
            let items = state.providers.search_enabled(q, &configs).await;
            for item in &items {
                let _ = state.db.upsert_anime(item, None);
            }
            return Ok(items);
        }

        let combined = state.providers.latest_enabled(page, 20, &configs).await;
        for item in &combined {
            let _ = state.db.upsert_anime(item, None);
        }
        return Ok(combined);
    }

    match state.shiki.catalog(query.as_deref(), &order, page, 24).await {
        Ok(items) => {
            for item in &items {
                let _ = state.db.upsert_anime(item, None);
            }
            Ok(items)
        }
        Err(e) => {
            // Fallback to enabled providers if Shikimori is unreachable or rate-limited
            tracing::warn!("Shikimori catalog failed ({}), falling back to providers", e);
            let configs = state.db.list_provider_configs().map_err(|err| err.to_string())?;
            if let Some(q) = query.as_deref().map(str::trim).filter(|q| !q.is_empty()) {
                Ok(state.providers.search_enabled(q, &configs).await)
            } else if let Some(cfg) = configs.into_iter().find(|c| c.enabled) {
                if let Some(prov) = state.providers.get(&cfg.provider_id) {
                    prov.latest(page, 24, &cfg).await.map_err(|err| err.to_string())
                } else {
                    Err(e.to_string())
                }
            } else {
                Err(e.to_string())
            }
        }
    }
}

#[tauri::command]
pub async fn get_anime_details(
    state: State<'_, AppState>,
    anime: AnimeSummary,
) -> Result<AnimeDetails, String> {
    let original_hint = anime.source_hint.clone();
    let direct_owned: Option<(String, String)> = original_hint
        .as_deref()
        .and_then(|s| s.split_once(':'))
        .filter(|(pid, _)| *pid != "shikimori")
        .map(|(p, id)| (p.to_string(), id.to_string()));
    let direct_ref = direct_owned
        .as_ref()
        .map(|(p, id)| (p.as_str(), id.as_str()));

    let configs = state.db.list_provider_configs().map_err(|e| e.to_string())?;

    let shiki_fut = async {
        if let Some(shiki_id) = anime.shikimori_id {
            tokio::time::timeout(
                std::time::Duration::from_secs(6),
                state.shiki.details(shiki_id),
            )
            .await
            .ok()
            .and_then(|r| r.ok())
        } else {
            None
        }
    };

    let sources_fut = state.providers.resolve_sources(
        &anime.title_ru,
        anime.title_en.as_deref(),
        anime.shikimori_id,
        direct_ref,
        &configs,
    );

    let (shiki_res, sources) = tokio::join!(shiki_fut, sources_fut);

    let mut summary = anime.clone();
    summary.poster_url = summary
        .poster_url
        .filter(|p| !p.trim().is_empty() && !p.contains("missing_"));
    let mut synopsis = None;

    if let Some((mut shiki_sum, desc)) = shiki_res {
        shiki_sum.poster_url = summary
            .poster_url
            .clone()
            .or_else(|| shiki_sum.poster_url.filter(|p| !p.contains("missing_")));
        if original_hint.is_some() {
            shiki_sum.source_hint = original_hint;
        }
        summary = shiki_sum;
        synopsis = desc;
    } else if let Ok(Some((cached, desc))) = state.db.get_anime(&summary.anime_key) {
        if summary.poster_url.is_none() {
            summary.poster_url = cached.poster_url.filter(|p| !p.contains("missing_"));
        }
        if summary.genres.is_empty() && !cached.genres.is_empty() {
            summary.genres = cached.genres;
        }
        synopsis = desc;
    }

    if summary.poster_url.is_none() {
        summary.poster_url = sources
            .iter()
            .find_map(|s| s.poster_url.as_ref())
            .filter(|p| !p.trim().is_empty() && !p.contains("missing_"))
            .cloned();
    }

    if summary.poster_url.is_none() {
        summary.poster_url = anime_core::catalog::anilist::resolve_cover_cached(
            summary.mal_id,
            summary.shikimori_id,
            summary.title_en.as_deref(),
            &summary.title_ru,
        )
        .await;
    }

    let _ = state.db.upsert_anime(&summary, synopsis.as_deref());

    Ok(AnimeDetails {
        summary,
        synopsis,
        sources,
    })
}

#[tauri::command]
pub async fn get_episode_streams(
    state: State<'_, AppState>,
    provider_id: String,
    episode_ref: String,
    anime_key: String,
    episode_num: f64,
    voiceover_id: String,
) -> Result<StreamsResponse, String> {
    let local_file_path = state
        .db
        .find_completed_download(&anime_key, episode_num, Some(&voiceover_id))
        .map_err(|e| e.to_string())?
        .map(|d| d.file_path);

    let configs = state.db.list_provider_configs().map_err(|e| e.to_string())?;
    let cfg = configs
        .into_iter()
        .find(|c| c.provider_id == provider_id)
        .ok_or_else(|| format!("Unknown provider {}", provider_id))?;

    let prov = state
        .providers
        .get(&provider_id)
        .ok_or_else(|| format!("Provider {} not registered", provider_id))?;

    let streams = match prov.get_streams(&episode_ref, &cfg).await {
        Ok(s) => s,
        Err(e) => {
            if local_file_path.is_some() {
                vec![]
            } else {
                return Err(e.to_string());
            }
        }
    };

    Ok(StreamsResponse {
        local_file_path,
        streams,
    })
}

#[tauri::command]
pub fn save_watch_progress(state: State<'_, AppState>, progress: WatchProgress) -> Result<(), String> {
    state.db.save_watch_progress(&progress).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_watch_progress(
    state: State<'_, AppState>,
    anime_key: String,
) -> Result<Option<WatchProgress>, String> {
    state.db.get_watch_progress(&anime_key).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_history(state: State<'_, AppState>, limit: Option<i64>) -> Result<Vec<HistoryEntry>, String> {
    state.db.list_history(limit.unwrap_or(40)).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_favorite(
    state: State<'_, AppState>,
    anime_key: String,
    list_status: String,
    watched_episodes: i32,
    user_score: Option<i32>,
) -> Result<(), String> {
    state
        .db
        .set_favorite(&anime_key, &list_status, watched_episodes, user_score)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_favorites(state: State<'_, AppState>) -> Result<Vec<FavoriteEntry>, String> {
    state.db.list_favorites().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn remove_favorite(state: State<'_, AppState>, anime_key: String) -> Result<(), String> {
    state.db.remove_favorite(&anime_key).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_providers(state: State<'_, AppState>) -> Result<Vec<ProviderConfig>, String> {
    state.db.list_provider_configs().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_provider(state: State<'_, AppState>, config: ProviderConfig) -> Result<(), String> {
    state.db.update_provider_config(&config).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    let mut s = state.db.get_settings().map_err(|e| e.to_string())?;
    if s.download_dir.is_empty() {
        s.download_dir = state.default_download_dir.to_string_lossy().to_string();
    }
    Ok(s)
}

#[tauri::command]
pub fn save_settings(state: State<'_, AppState>, settings: AppSettings) -> Result<(), String> {
    state.db.save_settings(&settings).map_err(|e| e.to_string())
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn start_download(
    app: AppHandle,
    state: State<'_, AppState>,
    anime_key: String,
    anime_title: String,
    episode_num: f64,
    episode_title: Option<String>,
    provider_id: String,
    voiceover_id: String,
    voiceover_name: String,
    quality: String,
    stream_url: String,
    format: StreamFormat,
    headers: HashMap<String, String>,
) -> Result<DownloadTask, String> {
    let settings = state.db.get_settings().map_err(|e| e.to_string())?;
    let dir = if settings.download_dir.is_empty() {
        state.default_download_dir.clone()
    } else {
        PathBuf::from(settings.download_dir)
    };

    let cb: ProgressCallback = Arc::new(move |task| {
        let _ = app.emit("download-progress", &task);
    });

    state
        .downloader
        .enqueue(
            anime_key,
            anime_title,
            episode_num,
            episode_title,
            provider_id,
            voiceover_id,
            voiceover_name,
            quality,
            stream_url,
            format,
            headers,
            &dir,
            Some(cb),
        )
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_downloads(state: State<'_, AppState>) -> Result<Vec<DownloadTask>, String> {
    state.db.list_downloads().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn cancel_download(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.downloader.cancel(&id).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_download(
    state: State<'_, AppState>,
    id: String,
    delete_file: bool,
) -> Result<(), String> {
    if let Some(path) = state.db.delete_download(&id).map_err(|e| e.to_string())? {
        if delete_file {
            let _ = std::fs::remove_file(path);
        }
    }
    Ok(())
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tauri::command]
pub fn toggle_pip(
    window: tauri::WebviewWindow,
    pip: State<'_, PipController>,
    enable: Option<bool>,
) -> Result<PipStatus, String> {
    pip.toggle_pip(&window, enable)
}

#[cfg(any(target_os = "android", target_os = "ios"))]
#[tauri::command]
pub fn toggle_pip(
    app: AppHandle,
    enable: Option<bool>,
) -> Result<PipStatus, String> {
    use tauri::Manager;
    let target = enable.unwrap_or(true);
    if target {
        let _ = app
            .state::<tauri_plugin_hikari_player::HikariPlayer<tauri::Wry>>()
            .enter_pip(tauri_plugin_hikari_player::FlagArgs { enabled: true });
    }
    Ok(PipStatus {
        is_pip: target,
        click_through: false,
    })
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tauri::command]
pub fn set_click_through(
    window: tauri::WebviewWindow,
    pip: State<'_, PipController>,
    enable: Option<bool>,
) -> Result<PipStatus, String> {
    pip.set_click_through(&window, enable)
}

#[cfg(any(target_os = "android", target_os = "ios"))]
#[tauri::command]
pub fn set_click_through(_enable: Option<bool>) -> Result<PipStatus, String> {
    Ok(PipStatus {
        is_pip: false,
        click_through: false,
    })
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tauri::command]
pub fn get_pip_status(pip: State<'_, PipController>) -> PipStatus {
    pip.status()
}

#[cfg(any(target_os = "android", target_os = "ios"))]
#[tauri::command]
pub fn get_pip_status() -> PipStatus {
    PipStatus {
        is_pip: false,
        click_through: false,
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tauri::command]
pub fn resize_pip_aspect(
    window: tauri::WebviewWindow,
    pip: State<'_, PipController>,
    width: u32,
) -> Result<(), String> {
    pip.resize_pip(&window, width)
}

#[cfg(any(target_os = "android", target_os = "ios"))]
#[tauri::command]
pub fn resize_pip_aspect(_width: u32) -> Result<(), String> {
    Ok(())
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tauri::command]
pub fn set_discord_presence(
    rpc: State<'_, DiscordController>,
    mut payload: DiscordPresencePayload,
) -> Result<(), String> {
    let needs_anilist = payload
        .title_ru
        .as_deref()
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false)
        && !payload
            .large_image_url
            .as_deref()
            .map(|u| u.contains("anilist.co"))
            .unwrap_or(false);

    if needs_anilist {
        let title_ru = payload.title_ru.clone().unwrap_or_default();
        if let Some(Some(cover)) = anime_core::catalog::anilist::get_cached_cover(
            payload.mal_id,
            payload.shikimori_id,
            payload.title_en.as_deref(),
            &title_ru,
        ) {
            payload.large_image_url = Some(cover);
            rpc.update(payload);
            return Ok(());
        }
    }

    let seq = rpc.update(payload.clone());
    if needs_anilist {
        let rpc_ctrl = (*rpc).clone();
        tauri::async_runtime::spawn(async move {
            let title_ru = payload.title_ru.clone().unwrap_or_default();
            if let Some(cover) = anime_core::catalog::anilist::resolve_cover_cached(
                payload.mal_id,
                payload.shikimori_id,
                payload.title_en.as_deref(),
                &title_ru,
            )
            .await
            {
                let mut updated = payload;
                updated.large_image_url = Some(cover);
                rpc_ctrl.update_if_seq(seq, updated);
            }
        });
    }
    Ok(())
}

#[cfg(any(target_os = "android", target_os = "ios"))]
#[tauri::command]
pub fn set_discord_presence(_payload: DiscordPresencePayload) -> Result<(), String> {
    Ok(())
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tauri::command]
pub fn clear_discord_presence(rpc: State<'_, DiscordController>) -> Result<(), String> {
    rpc.clear();
    Ok(())
}

#[cfg(any(target_os = "android", target_os = "ios"))]
#[tauri::command]
pub fn clear_discord_presence() -> Result<(), String> {
    Ok(())
}

#[tauri::command]
pub fn open_external_url(app: AppHandle, url: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let trimmed = url.trim();
    if !trimmed.starts_with("https://") && !trimmed.starts_with("http://") {
        return Err("Only http/https URLs are supported".to_string());
    }
    app.opener()
        .open_url(trimmed, None::<&str>)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_shiki_auth(state: State<'_, AppState>) -> Result<Option<ShikimoriAuthInfo>, String> {
    state.db.get_shiki_auth().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn build_shiki_auth_url(client_id: String, redirect_uri: String) -> String {
    ShikimoriClient::build_authorize_url(&client_id, &redirect_uri)
}

#[tauri::command]
pub async fn complete_shiki_auth(
    state: State<'_, AppState>,
    client_id: String,
    client_secret: String,
    code: String,
    redirect_uri: String,
) -> Result<ShikimoriAuthInfo, String> {
    let auth = state
        .shiki
        .exchange_code(&client_id, &client_secret, &code, &redirect_uri)
        .await
        .map_err(|e| e.to_string())?;
    state.db.save_shiki_auth(&auth).map_err(|e| e.to_string())?;
    Ok(auth)
}

#[tauri::command]
pub fn logout_shiki(state: State<'_, AppState>) -> Result<(), String> {
    state.db.clear_shiki_auth().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn sync_shiki_rate(
    state: State<'_, AppState>,
    shikimori_id: i64,
    status: String,
    episodes: i32,
    score: Option<i32>,
) -> Result<(), String> {
    let auth = state
        .db
        .get_shiki_auth()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Not authorized on Shikimori".to_string())?;
    state
        .shiki
        .sync_user_rate(&auth, shikimori_id, &status, episodes, score)
        .await
        .map_err(|e| e.to_string())
}

// ---- Manga commands ----

#[tauri::command]
pub async fn fetch_manga_catalog(
    state: State<'_, AppState>,
    query: Option<String>,
    order: Option<String>,
    page: Option<u32>,
    source_mode: Option<String>,
) -> Result<Vec<MangaSummary>, String> {
    let page = page.unwrap_or(1);
    let order = order.unwrap_or_else(|| "popularity".to_string());
    let mode = source_mode.unwrap_or_else(|| "providers".to_string());

    if mode == "shikimori" {
        match state
            .shiki
            .manga_catalog(query.as_deref(), &order, page, 24)
            .await
        {
            Ok(items) => {
                for item in &items {
                    let _ = state.db.upsert_manga(item, None);
                }
                return Ok(items);
            }
            Err(e) => {
                tracing::warn!(
                    "Shikimori manga catalog failed ({}), falling back to providers",
                    e
                );
            }
        }
    }

    let configs = state
        .db
        .list_manga_provider_configs()
        .map_err(|e| e.to_string())?;

    if let Some(q) = query.as_deref().map(str::trim).filter(|q| !q.is_empty()) {
        if page > 1 {
            return Ok(vec![]);
        }
        let items = state.manga_providers.search_enabled(q, &configs).await;
        for item in &items {
            let _ = state.db.upsert_manga(item, None);
        }
        return Ok(items);
    }

    let items = state.manga_providers.latest_enabled(page, 24, &configs).await;
    for item in &items {
        let _ = state.db.upsert_manga(item, None);
    }
    Ok(items)
}

#[tauri::command]
pub async fn get_manga_details(
    state: State<'_, AppState>,
    manga: MangaSummary,
) -> Result<MangaDetails, String> {
    let direct_owned: Option<(String, String)> = manga
        .source_hint
        .as_deref()
        .or(Some(manga.manga_key.as_str()))
        .and_then(|s| s.split_once(':'))
        .filter(|(pid, _)| *pid != "shikimori" && *pid != "shiki-manga")
        .map(|(p, id)| (p.to_string(), id.to_string()));
    let direct_ref = direct_owned
        .as_ref()
        .map(|(p, id)| (p.as_str(), id.as_str()));

    let configs = state
        .db
        .list_manga_provider_configs()
        .map_err(|e| e.to_string())?;

    let cached_syn = state
        .db
        .get_manga(&manga.manga_key)
        .ok()
        .flatten()
        .and_then(|(_, syn)| syn);

    let shiki_fut = async {
        if let Some(shiki_id) = manga.shikimori_id {
            tokio::time::timeout(
                std::time::Duration::from_secs(6),
                state.shiki.manga_details(shiki_id),
            )
            .await
            .ok()
            .and_then(|r| r.ok())
        } else {
            None
        }
    };

    let sources_fut = state.manga_providers.resolve_sources(
        &manga.title_ru,
        manga.title_en.as_deref(),
        direct_ref,
        &configs,
    );

    let (shiki_res, (sources, fetched_syn)) = tokio::join!(shiki_fut, sources_fut);

    let mut summary = manga;
    let mut shiki_syn = None;
    if let Some((shiki_sum, syn)) = shiki_res {
        if summary.poster_url.is_none() {
            summary.poster_url = shiki_sum.poster_url;
        }
        if summary.genres.is_empty() {
            summary.genres = shiki_sum.genres;
        }
        if summary.score.is_none() {
            summary.score = shiki_sum.score;
        }
        if summary.chapters_total.is_none() {
            summary.chapters_total = shiki_sum.chapters_total;
        }
        if summary.volumes_total.is_none() {
            summary.volumes_total = shiki_sum.volumes_total;
        }
        if summary.mal_id.is_none() {
            summary.mal_id = shiki_sum.mal_id;
        }
        shiki_syn = syn;
    }

    let synopsis = shiki_syn.or(fetched_syn).or(cached_syn);
    let _ = state.db.upsert_manga(&summary, synopsis.as_deref());

    Ok(MangaDetails {
        summary,
        synopsis,
        sources,
    })
}

#[tauri::command]
pub async fn get_manga_pages(
    state: State<'_, AppState>,
    provider_id: String,
    chapter_ref: String,
) -> Result<Vec<MangaPage>, String> {
    if let Ok(Some(dir_path)) = state.db.find_completed_manga_download(&chapter_ref) {
        let local_pages = list_local_chapter_pages(std::path::Path::new(&dir_path));
        if !local_pages.is_empty() {
            return Ok(local_pages);
        }
    }

    let configs = state
        .db
        .list_manga_provider_configs()
        .map_err(|e| e.to_string())?;
    let cfg = configs
        .into_iter()
        .find(|c| c.provider_id == provider_id)
        .ok_or_else(|| format!("Unknown manga provider: {}", provider_id))?;
    let prov = state
        .manga_providers
        .get(&provider_id)
        .ok_or_else(|| format!("Manga provider not registered: {}", provider_id))?;

    prov.get_pages(&chapter_ref, &cfg)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_reading_progress(
    state: State<'_, AppState>,
    progress: ReadingProgress,
) -> Result<(), String> {
    state
        .db
        .save_reading_progress(&progress)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_reading_progress(
    state: State<'_, AppState>,
    manga_key: String,
) -> Result<Option<ReadingProgress>, String> {
    state
        .db
        .get_reading_progress(&manga_key)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_manga_history(
    state: State<'_, AppState>,
    limit: Option<usize>,
) -> Result<Vec<MangaHistoryEntry>, String> {
    state
        .db
        .list_manga_history(limit.unwrap_or(40))
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_manga_favorite(
    state: State<'_, AppState>,
    manga_key: String,
    list_status: String,
    read_chapters: i32,
    user_score: Option<i32>,
) -> Result<(), String> {
    state
        .db
        .set_manga_favorite(&manga_key, &list_status, read_chapters, user_score)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_manga_favorites(
    state: State<'_, AppState>,
) -> Result<Vec<MangaFavoriteEntry>, String> {
    state.db.list_manga_favorites().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn remove_manga_favorite(
    state: State<'_, AppState>,
    manga_key: String,
) -> Result<(), String> {
    state
        .db
        .remove_manga_favorite(&manga_key)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_manga_providers(state: State<'_, AppState>) -> Result<Vec<ProviderConfig>, String> {
    state
        .db
        .list_manga_provider_configs()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_manga_provider(
    state: State<'_, AppState>,
    config: ProviderConfig,
) -> Result<(), String> {
    state
        .db
        .save_manga_provider_config(&config)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn sync_shiki_manga_rate(
    state: State<'_, AppState>,
    shikimori_id: i64,
    status: String,
    chapters: i32,
    score: Option<i32>,
) -> Result<(), String> {
    let auth = state
        .db
        .get_shiki_auth()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Not authorized on Shikimori".to_string())?;
    state
        .shiki
        .sync_manga_user_rate(&auth, shikimori_id, &status, chapters, score)
        .await
        .map_err(|e| e.to_string())
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn start_manga_download(
    app: AppHandle,
    state: State<'_, AppState>,
    manga_key: String,
    manga_title: String,
    provider_id: String,
    chapter_ref: String,
    chapter_num: f64,
    chapter_label: String,
    chapter_title: Option<String>,
    language: String,
) -> Result<MangaDownloadTask, String> {
    let configs = state
        .db
        .list_manga_provider_configs()
        .map_err(|e| e.to_string())?;
    let cfg = configs
        .into_iter()
        .find(|c| c.provider_id == provider_id)
        .ok_or_else(|| format!("Unknown manga provider: {}", provider_id))?;
    let prov = state
        .manga_providers
        .get(&provider_id)
        .ok_or_else(|| format!("Manga provider not registered: {}", provider_id))?;

    let pages = prov
        .get_pages(&chapter_ref, &cfg)
        .await
        .map_err(|e| e.to_string())?;

    let settings = state.db.get_settings().unwrap_or_default();
    let dl_dir = if settings.download_dir.trim().is_empty() {
        state.default_download_dir.clone()
    } else {
        PathBuf::from(settings.download_dir)
    };

    let cb: MangaProgressCallback = Arc::new(move |task| {
        let _ = app.emit("manga-download-progress", &task);
    });

    state
        .manga_downloader
        .enqueue(
            manga_key,
            manga_title,
            provider_id,
            chapter_ref,
            chapter_num,
            chapter_label,
            chapter_title,
            language,
            pages,
            &dl_dir,
            Some(cb),
        )
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_manga_downloads(state: State<'_, AppState>) -> Result<Vec<MangaDownloadTask>, String> {
    state
        .db
        .list_manga_downloads()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn cancel_manga_download(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state
        .manga_downloader
        .cancel(&id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_manga_download(
    state: State<'_, AppState>,
    id: String,
    delete_files: bool,
) -> Result<(), String> {
    if let Some(dir_path) = state
        .db
        .delete_manga_download(&id)
        .map_err(|e| e.to_string())?
    {
        if delete_files {
            let _ = std::fs::remove_dir_all(dir_path);
        }
    }
    Ok(())
}
