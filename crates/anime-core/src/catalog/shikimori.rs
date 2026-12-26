use crate::error::Result;
use crate::manga::models::MangaSummary;
use crate::models::{AnimeSummary, ShikimoriAuthInfo};
use reqwest::Client;
use serde::Deserialize;
use std::time::Duration;

const SHIKI_BASE: &str = "https://shikimori.one";
const SHIKI_UA: &str = "Hikari/0.1 (Desktop)";

#[derive(Clone)]
pub struct ShikimoriClient {
    http: Client,
}

#[derive(Debug, Deserialize)]
struct ShikiAnimeItem {
    id: i64,
    name: String,
    russian: Option<String>,
    image: Option<ShikiImage>,
    kind: Option<String>,
    score: Option<String>,
    status: Option<String>,
    episodes: Option<i32>,
    aired_on: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ShikiAnimeDetail {
    id: i64,
    name: String,
    russian: Option<String>,
    image: Option<ShikiImage>,
    kind: Option<String>,
    score: Option<String>,
    status: Option<String>,
    episodes: Option<i32>,
    aired_on: Option<String>,
    description: Option<String>,
    myanimelist_id: Option<i64>,
    #[serde(default)]
    genres: Vec<ShikiGenre>,
}

#[derive(Debug, Deserialize)]
struct ShikiMangaItem {
    id: i64,
    name: String,
    russian: Option<String>,
    image: Option<ShikiImage>,
    kind: Option<String>,
    score: Option<String>,
    status: Option<String>,
    chapters: Option<i32>,
    volumes: Option<i32>,
    aired_on: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ShikiMangaDetail {
    id: i64,
    name: String,
    russian: Option<String>,
    image: Option<ShikiImage>,
    kind: Option<String>,
    score: Option<String>,
    status: Option<String>,
    chapters: Option<i32>,
    volumes: Option<i32>,
    aired_on: Option<String>,
    description: Option<String>,
    myanimelist_id: Option<i64>,
    #[serde(default)]
    genres: Vec<ShikiGenre>,
}

#[derive(Debug, Deserialize)]
struct ShikiGenre {
    russian: Option<String>,
    name: String,
}

#[derive(Debug, Deserialize)]
struct ShikiImage {
    original: Option<String>,
    preview: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ShikiTokenResp {
    access_token: String,
    refresh_token: String,
    expires_in: i64,
    created_at: i64,
}

#[derive(Debug, Deserialize)]
struct ShikiWhoami {
    id: i64,
    nickname: String,
    avatar: Option<String>,
}

impl ShikimoriClient {
    pub fn new() -> Result<Self> {
        let http = Client::builder()
            .user_agent(SHIKI_UA)
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(20))
            .build()?;
        Ok(Self { http })
    }

    pub async fn catalog(
        &self,
        query: Option<&str>,
        order: &str,
        page: u32,
        limit: u32,
    ) -> Result<Vec<AnimeSummary>> {
        let mut url = format!(
            "{}/api/animes?page={}&limit={}&order={}",
            SHIKI_BASE,
            page.max(1),
            limit.clamp(1, 50),
            urlencoding::encode(order)
        );
        if let Some(q) = query.map(str::trim).filter(|q| !q.is_empty()) {
            url.push_str("&search=");
            url.push_str(&urlencoding::encode(q));
        }

        let items: Vec<ShikiAnimeItem> = self.http.get(&url).send().await?.error_for_status()?.json().await?;
        Ok(items.into_iter().map(Self::map_item).collect())
    }

    pub async fn details(&self, shikimori_id: i64) -> Result<(AnimeSummary, Option<String>)> {
        let url = format!("{}/api/animes/{}", SHIKI_BASE, shikimori_id);
        let item: ShikiAnimeDetail = self.http.get(&url).send().await?.error_for_status()?.json().await?;

        let poster_url = item
            .image
            .as_ref()
            .and_then(|img| img.original.as_deref().or(img.preview.as_deref()))
            .filter(|p| !p.trim().is_empty() && !p.contains("missing_"))
            .map(abs_shiki_url);

        let year = item
            .aired_on
            .as_deref()
            .and_then(|s| s.get(0..4))
            .and_then(|y| y.parse::<i32>().ok());

        let summary = AnimeSummary {
            anime_key: format!("shiki:{}", item.id),
            shikimori_id: Some(item.id),
            mal_id: item.myanimelist_id,
            title_ru: item
                .russian
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| item.name.clone()),
            title_en: Some(item.name),
            kind: item.kind,
            status: item.status,
            year,
            episodes_total: item.episodes,
            score: item.score.and_then(|s| s.parse::<f64>().ok()),
            poster_url,
            genres: item
                .genres
                .into_iter()
                .map(|g| g.russian.unwrap_or(g.name))
                .collect(),
            source_hint: Some("shikimori".to_string()),
        };

        Ok((summary, item.description))
    }

    pub fn build_authorize_url(client_id: &str, redirect_uri: &str) -> String {
        format!(
            "{}/oauth/authorize?client_id={}&redirect_uri={}&response_type=code&scope=user_rates",
            SHIKI_BASE,
            urlencoding::encode(client_id),
            urlencoding::encode(redirect_uri)
        )
    }

    pub async fn exchange_code(
        &self,
        client_id: &str,
        client_secret: &str,
        code: &str,
        redirect_uri: &str,
    ) -> Result<ShikimoriAuthInfo> {
        let resp: ShikiTokenResp = self
            .http
            .post(format!("{}/oauth/token", SHIKI_BASE))
            .form(&[
                ("grant_type", "authorization_code"),
                ("client_id", client_id),
                ("client_secret", client_secret),
                ("code", code),
                ("redirect_uri", redirect_uri),
            ])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        let whoami: Option<ShikiWhoami> = self
            .http
            .get(format!("{}/api/users/whoami", SHIKI_BASE))
            .bearer_auth(&resp.access_token)
            .send()
            .await?
            .json()
            .await
            .ok();

        Ok(ShikimoriAuthInfo {
            user_id: whoami.as_ref().map(|w| w.id),
            nickname: whoami.as_ref().map(|w| w.nickname.clone()),
            avatar_url: whoami.and_then(|w| w.avatar),
            access_token: resp.access_token,
            refresh_token: resp.refresh_token,
            expires_at: resp.created_at + resp.expires_in,
        })
    }

    pub async fn sync_user_rate(
        &self,
        auth: &ShikimoriAuthInfo,
        shikimori_id: i64,
        status: &str,
        episodes: i32,
        score: Option<i32>,
    ) -> Result<()> {
        let user_id = auth
            .user_id
            .ok_or_else(|| crate::error::CoreError::InvalidInput("Missing Shikimori user_id".into()))?;

        let mut payload = serde_json::json!({
            "user_rate": {
                "user_id": user_id,
                "target_id": shikimori_id,
                "target_type": "Anime",
                "status": status,
                "episodes": episodes,
            }
        });
        if let Some(sc) = score {
            payload["user_rate"]["score"] = serde_json::json!(sc);
        }

        self.http
            .post(format!("{}/api/v2/user_rates", SHIKI_BASE))
            .bearer_auth(&auth.access_token)
            .json(&payload)
            .send()
            .await?
            .error_for_status()?;
        Ok(())
    }

    pub async fn manga_catalog(
        &self,
        query: Option<&str>,
        order: &str,
        page: u32,
        limit: u32,
    ) -> Result<Vec<MangaSummary>> {
        let mut url = format!(
            "{}/api/mangas?page={}&limit={}&order={}",
            SHIKI_BASE,
            page.max(1),
            limit.clamp(1, 50),
            urlencoding::encode(order)
        );
        if let Some(q) = query.map(str::trim).filter(|q| !q.is_empty()) {
            url.push_str("&search=");
            url.push_str(&urlencoding::encode(q));
        }
        let items: Vec<ShikiMangaItem> = self
            .http
            .get(&url)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok(items.into_iter().map(Self::map_manga_item).collect())
    }

    pub async fn manga_details(
        &self,
        shikimori_id: i64,
    ) -> Result<(MangaSummary, Option<String>)> {
        let url = format!("{}/api/mangas/{}", SHIKI_BASE, shikimori_id);
        let item: ShikiMangaDetail = self
            .http
            .get(&url)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        let poster_url = item
            .image
            .as_ref()
            .and_then(|img| img.original.as_deref().or(img.preview.as_deref()))
            .filter(|p| !p.trim().is_empty() && !p.contains("missing_"))
            .map(abs_shiki_url);
        let year = item
            .aired_on
            .as_deref()
            .and_then(|s| s.get(0..4))
            .and_then(|y| y.parse::<i32>().ok());
        let genres = item
            .genres
            .into_iter()
            .map(|g| g.russian.filter(|r| !r.is_empty()).unwrap_or(g.name))
            .collect();

        let summary = MangaSummary {
            manga_key: format!("shiki-manga:{}", item.id),
            shikimori_id: Some(item.id),
            mal_id: item.myanimelist_id,
            title_ru: item
                .russian
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| item.name.clone()),
            title_en: Some(item.name),
            kind: item.kind,
            status: item.status,
            year,
            chapters_total: item.chapters.filter(|&c| c > 0),
            volumes_total: item.volumes.filter(|&v| v > 0),
            score: item.score.and_then(|s| s.parse::<f64>().ok()),
            poster_url,
            genres,
            source_hint: Some("shikimori".to_string()),
        };
        Ok((summary, item.description))
    }

    pub async fn sync_manga_user_rate(
        &self,
        auth: &ShikimoriAuthInfo,
        shikimori_id: i64,
        status: &str,
        chapters: i32,
        score: Option<i32>,
    ) -> Result<()> {
        let user_id = auth
            .user_id
            .ok_or_else(|| crate::error::CoreError::InvalidInput("Missing Shikimori user_id".into()))?;

        let mut payload = serde_json::json!({
            "user_rate": {
                "user_id": user_id,
                "target_id": shikimori_id,
                "target_type": "Manga",
                "status": status,
                "chapters": chapters,
            }
        });
        if let Some(sc) = score {
            payload["user_rate"]["score"] = serde_json::json!(sc);
        }

        self.http
            .post(format!("{}/api/v2/user_rates", SHIKI_BASE))
            .bearer_auth(&auth.access_token)
            .json(&payload)
            .send()
            .await?
            .error_for_status()?;
        Ok(())
    }

    fn map_manga_item(item: ShikiMangaItem) -> MangaSummary {
        let poster_url = item
            .image
            .as_ref()
            .and_then(|img| img.original.as_deref().or(img.preview.as_deref()))
            .filter(|p| !p.trim().is_empty() && !p.contains("missing_"))
            .map(abs_shiki_url);
        let year = item
            .aired_on
            .as_deref()
            .and_then(|s| s.get(0..4))
            .and_then(|y| y.parse::<i32>().ok());
        MangaSummary {
            manga_key: format!("shiki-manga:{}", item.id),
            shikimori_id: Some(item.id),
            mal_id: None,
            title_ru: item
                .russian
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| item.name.clone()),
            title_en: Some(item.name),
            kind: item.kind,
            status: item.status,
            year,
            chapters_total: item.chapters.filter(|&c| c > 0),
            volumes_total: item.volumes.filter(|&v| v > 0),
            score: item.score.and_then(|s| s.parse::<f64>().ok()),
            poster_url,
            genres: vec![],
            source_hint: Some("shikimori".to_string()),
        }
    }

    fn map_item(item: ShikiAnimeItem) -> AnimeSummary {
        let poster_url = item
            .image
            .as_ref()
            .and_then(|img| img.original.as_deref().or(img.preview.as_deref()))
            .filter(|p| !p.trim().is_empty() && !p.contains("missing_"))
            .map(abs_shiki_url);
        let year = item
            .aired_on
            .as_deref()
            .and_then(|s| s.get(0..4))
            .and_then(|y| y.parse::<i32>().ok());
        AnimeSummary {
            anime_key: format!("shiki:{}", item.id),
            shikimori_id: Some(item.id),
            mal_id: None,
            title_ru: item
                .russian
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| item.name.clone()),
            title_en: Some(item.name),
            kind: item.kind,
            status: item.status,
            year,
            episodes_total: item.episodes,
            score: item.score.and_then(|s| s.parse::<f64>().ok()),
            poster_url,
            genres: vec![],
            source_hint: Some("shikimori".to_string()),
        }
    }
}

fn abs_shiki_url(path: &str) -> String {
    if path.starts_with("http://") || path.starts_with("https://") {
        path.to_string()
    } else {
        format!("{}{}", SHIKI_BASE, path)
    }
}
