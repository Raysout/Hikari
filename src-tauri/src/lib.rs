mod commands;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod desktop;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod discord_rpc;

use anime_core::cache::prune_disk_cache;
use anime_core::catalog::shikimori::ShikimoriClient;
use anime_core::db::Database;
use anime_core::downloader::DownloadManager;
use anime_core::manga::downloader::MangaDownloadManager;
use anime_core::manga::image_cache::{decode_query_param, MangaImageProxy};
use anime_core::manga::providers::MangaProviderRegistry;
use anime_core::providers::ProviderRegistry;
use commands::AppState;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "anime_core=info,anime_watching_app_lib=info".into()),
        )
        .init();

    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_hikari_player::init());

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let builder = builder.plugin(tauri_plugin_libmpv::init());

    builder
        .register_asynchronous_uri_scheme_protocol("hikari-manga", |ctx, request, responder| {
            let app_handle = ctx.app_handle().clone();
            let query = request.uri().query().unwrap_or("").to_string();
            tauri::async_runtime::spawn(async move {
                let Some(url) = decode_query_param(&query, "url") else {
                    let resp = tauri::http::Response::builder()
                        .status(400)
                        .body(b"Missing url param".to_vec())
                        .unwrap();
                    responder.respond(resp);
                    return;
                };
                let provider = decode_query_param(&query, "provider");
                let state = app_handle.state::<AppState>();
                let headers = state.manga_providers.image_headers_for(provider.as_deref());
                match state.manga_images.fetch_image(&url, &headers).await {
                    Ok((bytes, content_type)) => {
                        let resp = tauri::http::Response::builder()
                            .status(200)
                            .header("Content-Type", content_type)
                            .header("Access-Control-Allow-Origin", "*")
                            .header("Cache-Control", "public, max-age=86400")
                            .body(bytes)
                            .unwrap();
                        responder.respond(resp);
                    }
                    Err(e) => {
                        tracing::warn!("hikari-manga image fetch failed for {}: {}", url, e);
                        let resp = tauri::http::Response::builder()
                            .status(502)
                            .header("Access-Control-Allow-Origin", "*")
                            .body(e.to_string().into_bytes())
                            .unwrap();
                        responder.respond(resp);
                    }
                }
            });
        })
        .setup(|app| {
            let app_data = app.path().app_data_dir()?;
            let db_path = app_data.join("hikari.db");
            let cache_dir = app_data.join("cache");
            let manga_cache_dir = cache_dir.join("manga");
            let _ = std::fs::create_dir_all(&manga_cache_dir);
            let _ = prune_disk_cache(&cache_dir, 150 * 1024 * 1024);

            let default_download_dir = app
                .path()
                .download_dir()
                .unwrap_or_else(|_| app_data.clone())
                .join("Hikari");

            let db = Database::open(&db_path).map_err(|e| e.to_string())?;
            let settings = db.get_settings().unwrap_or_default();
            let shiki = ShikimoriClient::new().map_err(|e| e.to_string())?;
            let providers = ProviderRegistry::new().map_err(|e| e.to_string())?;
            let manga_providers = MangaProviderRegistry::new().map_err(|e| e.to_string())?;
            let manga_images = MangaImageProxy::new(manga_cache_dir).map_err(|e| e.to_string())?;
            let manga_downloader = MangaDownloadManager::new(
                db.clone(),
                manga_images.clone(),
                settings.max_concurrent_downloads as usize,
            );

            let bundled_ffmpeg = app
                .path()
                .resource_dir()
                .ok()
                .map(|r| r.join("bin").join(if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" }))
                .filter(|p| p.exists());

            let downloader = DownloadManager::new(
                db.clone(),
                settings.max_concurrent_downloads as usize,
                bundled_ffmpeg,
            )
            .map_err(|e| e.to_string())?;

            app.manage(AppState {
                db,
                shiki,
                providers,
                manga_providers,
                manga_images,
                manga_downloader,
                downloader,
                default_download_dir,
            });

            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            {
                app.manage(desktop::PipController::default());
                app.manage(discord_rpc::DiscordController::new());
                desktop::register_global_shortcuts(app.handle());
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::fetch_catalog,
            commands::get_anime_details,
            commands::get_episode_streams,
            commands::save_watch_progress,
            commands::get_watch_progress,
            commands::list_history,
            commands::set_favorite,
            commands::list_favorites,
            commands::remove_favorite,
            commands::list_providers,
            commands::save_provider,
            commands::get_settings,
            commands::save_settings,
            commands::start_download,
            commands::list_downloads,
            commands::cancel_download,
            commands::delete_download,
            commands::toggle_pip,
            commands::set_click_through,
            commands::get_pip_status,
            commands::resize_pip_aspect,
            commands::get_shiki_auth,
            commands::build_shiki_auth_url,
            commands::complete_shiki_auth,
            commands::logout_shiki,
            commands::sync_shiki_rate,
            commands::set_discord_presence,
            commands::clear_discord_presence,
            commands::open_external_url,
            commands::fetch_manga_catalog,
            commands::get_manga_details,
            commands::get_manga_pages,
            commands::save_reading_progress,
            commands::get_reading_progress,
            commands::list_manga_history,
            commands::set_manga_favorite,
            commands::list_manga_favorites,
            commands::remove_manga_favorite,
            commands::list_manga_providers,
            commands::save_manga_provider,
            commands::sync_shiki_manga_rate,
            commands::start_manga_download,
            commands::list_manga_downloads,
            commands::cancel_manga_download,
            commands::delete_manga_download,
        ])
        .on_window_event(|_window, _event| {
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            if let tauri::WindowEvent::Destroyed = _event {
                if let Some(rpc) = _window.try_state::<discord_rpc::DiscordController>() {
                    rpc.clear();
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
