use reqwest::Client;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

const ANILIST_URL: &str = "https://graphql.anilist.co";

static COVER_CACHE: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();
static ANILIST_HTTP: OnceLock<Client> = OnceLock::new();

#[derive(Deserialize)]
struct AniListResp {
    data: Option<AniListData>,
}

#[derive(Deserialize)]
struct AniListData {
    #[serde(rename = "Media")]
    media: Option<AniListMedia>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AniListMedia {
    cover_image: Option<AniListCover>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AniListCover {
    extra_large: Option<String>,
    large: Option<String>,
}

fn cache() -> &'static Mutex<HashMap<String, Option<String>>> {
    COVER_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn http_client() -> &'static Client {
    ANILIST_HTTP.get_or_init(|| {
        Client::builder()
            .user_agent("Hikari/0.1 (Desktop)")
            .connect_timeout(Duration::from_secs(3))
            .timeout(Duration::from_secs(4))
            .build()
            .unwrap_or_else(|_| Client::new())
    })
}

fn build_cache_key(
    mal_id: Option<i64>,
    shikimori_id: Option<i64>,
    title_en: Option<&str>,
    title_ru: &str,
) -> String {
    if let Some(id) = mal_id.or(shikimori_id).filter(|v| *v > 0) {
        return format!("mal:{}", id);
    }
    if let Some(en) = title_en.map(str::trim).filter(|s| !s.is_empty()) {
        return format!("en:{}", en.to_lowercase());
    }
    format!("ru:{}", title_ru.trim().to_lowercase())
}

pub fn get_cached_cover(
    mal_id: Option<i64>,
    shikimori_id: Option<i64>,
    title_en: Option<&str>,
    title_ru: &str,
) -> Option<Option<String>> {
    let key = build_cache_key(mal_id, shikimori_id, title_en, title_ru);
    cache().lock().ok()?.get(&key).cloned()
}

async fn query_anilist(body: serde_json::Value) -> Option<String> {
    let resp: AniListResp = http_client()
        .post(ANILIST_URL)
        .json(&body)
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?
        .json()
        .await
        .ok()?;
    let cover = resp.data?.media?.cover_image?;
    cover.extra_large.or(cover.large).filter(|u| {
        let t = u.trim();
        t.starts_with("https://") || t.starts_with("http://")
    })
}

/// Resolves a globally reachable `s4.anilist.co` anime cover URL with in-memory caching.
pub async fn resolve_cover_cached(
    mal_id: Option<i64>,
    shikimori_id: Option<i64>,
    title_en: Option<&str>,
    title_ru: &str,
) -> Option<String> {
    let key = build_cache_key(mal_id, shikimori_id, title_en, title_ru);
    if let Some(cached) = cache().lock().ok().and_then(|g| g.get(&key).cloned()) {
        return cached;
    }

    let mut found = None;
    if let Some(id) = mal_id.or(shikimori_id).filter(|v| *v > 0) {
        found = query_anilist(serde_json::json!({
            "query": "query($mal:Int){Media(idMal:$mal,type:ANIME){coverImage{extraLarge large}}}",
            "variables": { "mal": id }
        }))
        .await;
    }

    if found.is_none() {
        if let Some(en) = title_en.map(str::trim).filter(|s| !s.is_empty()) {
            found = query_anilist(serde_json::json!({
                "query": "query($search:String){Media(search:$search,type:ANIME){coverImage{extraLarge large}}}",
                "variables": { "search": en }
            }))
            .await;
        }
    }

    if found.is_none() {
        let ru = title_ru.trim();
        if !ru.is_empty() {
            found = query_anilist(serde_json::json!({
                "query": "query($search:String){Media(search:$search,type:ANIME){coverImage{extraLarge large}}}",
                "variables": { "search": ru }
            }))
            .await;
        }
    }

    if let Ok(mut g) = cache().lock() {
        g.insert(key, found.clone());
    }
    found
}
