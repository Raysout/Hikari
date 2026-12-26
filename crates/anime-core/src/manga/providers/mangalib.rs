use crate::error::{CoreError, Result};
use crate::manga::models::{ChapterInfo, MangaPage, MangaSummary};
use crate::manga::providers::{MangaProvider, MangaSearchHit};
use crate::models::ProviderConfig;
use crate::providers::{normalize_scheme, resolve_base_url};
use async_trait::async_trait;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use tokio::sync::OnceCell;

const DEFAULT_BASE: &str = "https://api.cdnlibs.org/api";
const MANGALIB_REFERER: &str = "https://mangalib.me/";
const MANGALIB_ORIGIN: &str = "https://mangalib.me";
const DEFAULT_IMG_HOST: &str = "https://img2.imglib.info";

pub struct MangaLibProvider {
    http: Client,
    img_host_cache: OnceCell<String>,
}

#[derive(Debug, Deserialize)]
struct MlListResp<T> {
    #[serde(default = "Vec::new")]
    data: Vec<T>,
}

#[derive(Debug, Deserialize)]
struct MlSingleResp<T> {
    data: T,
}

#[derive(Debug, Deserialize)]
struct MlConstantsData {
    #[serde(default, rename = "imageServers")]
    image_servers: Vec<MlImageServer>,
}

#[derive(Debug, Deserialize)]
struct MlImageServer {
    id: String,
    url: String,
    #[serde(default)]
    site_ids: Vec<i32>,
}

#[derive(Debug, Deserialize)]
struct MlManga {
    id: i64,
    slug_url: Option<String>,
    slug: Option<String>,
    name: String,
    rus_name: Option<String>,
    eng_name: Option<String>,
    cover: Option<MlCover>,
    rating: Option<MlRating>,
    #[serde(rename = "releaseDateString")]
    release_date_string: Option<String>,
    #[serde(rename = "type")]
    kind: Option<MlLabel>,
    status: Option<MlLabel>,
    summary: Option<String>,
}

#[derive(Debug, Deserialize)]
struct MlCover {
    default: Option<String>,
    md: Option<String>,
    thumbnail: Option<String>,
}

#[derive(Debug, Deserialize)]
struct MlRating {
    average: Option<String>,
}

#[derive(Debug, Deserialize)]
struct MlLabel {
    label: Option<String>,
}

#[derive(Debug, Deserialize)]
struct MlChapter {
    id: i64,
    volume: Option<String>,
    number: String,
    name: Option<String>,
    #[serde(default)]
    branches: Vec<MlBranch>,
}

#[derive(Debug, Deserialize)]
struct MlBranch {
    branch_id: Option<i64>,
    created_at: Option<String>,
    #[serde(default)]
    teams: Vec<MlTeam>,
}

#[derive(Debug, Deserialize)]
struct MlTeam {
    name: String,
}

#[derive(Debug, Deserialize)]
struct MlChapterDetail {
    #[serde(default)]
    pages: Vec<MlPage>,
}

#[derive(Debug, Deserialize)]
struct MlPage {
    url: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct MlChapterRef {
    slug_url: String,
    number: String,
    volume: Option<String>,
    branch_id: Option<i64>,
}

impl MangaLibProvider {
    pub fn new(http: Client) -> Self {
        Self {
            http,
            img_host_cache: OnceCell::new(),
        }
    }

    async fn resolve_img_host(&self, base: &str) -> String {
        let host = self
            .img_host_cache
            .get_or_init(|| async {
                let url = format!("{}/constants?fields[]=imageServers", base);
                if let Ok(resp) = self.get_req(&url).send().await {
                    if let Ok(parsed) = resp.json::<MlSingleResp<MlConstantsData>>().await {
                        if let Some(srv) = parsed
                            .data
                            .image_servers
                            .iter()
                            .find(|s| s.id == "main" && s.site_ids.contains(&1) && !s.url.is_empty())
                            .or_else(|| {
                                parsed
                                    .data
                                    .image_servers
                                    .iter()
                                    .find(|s| s.site_ids.contains(&1) && !s.url.is_empty())
                            })
                        {
                            return srv.url.trim_end_matches('/').to_string();
                        }
                    }
                }
                DEFAULT_IMG_HOST.to_string()
            })
            .await;
        host.clone()
    }

    fn resolve_page_url(img_host: &str, raw: &str) -> String {
        let trimmed = raw.trim();
        if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
            trimmed.to_string()
        } else {
            // MangaLib returns relative paths starting with "//manga/..." or "/manga/..."
            format!(
                "{}/{}",
                img_host.trim_end_matches('/'),
                trimmed.trim_start_matches('/')
            )
        }
    }

    fn slug_of(m: &MlManga) -> String {
        m.slug_url
            .clone()
            .or_else(|| m.slug.clone())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| m.id.to_string())
    }

    fn cover_of(c: Option<&MlCover>) -> Option<String> {
        let c = c?;
        c.default
            .as_deref()
            .or(c.md.as_deref())
            .or(c.thumbnail.as_deref())
            .filter(|u| !u.trim().is_empty())
            .map(normalize_scheme)
    }

    fn map_kind(label: Option<&str>) -> Option<String> {
        let low = label?.to_lowercase();
        if low.contains("манхва") || low.contains("manhwa") {
            Some("manhwa".to_string())
        } else if low.contains("маньхуа") || low.contains("manhua") {
            Some("manhua".to_string())
        } else if low.contains("сингл") || low.contains("one") {
            Some("one_shot".to_string())
        } else {
            Some("manga".to_string())
        }
    }

    fn parse_year(s: Option<&str>) -> Option<i32> {
        let s = s?;
        s.split(|c: char| !c.is_ascii_digit())
            .find(|tok| tok.len() == 4)
            .and_then(|y| y.parse::<i32>().ok())
    }

    fn get_req(&self, url: &str) -> reqwest::RequestBuilder {
        self.http
            .get(url)
            .header("Site-Id", "1")
            .header("Origin", MANGALIB_ORIGIN)
            .header("Referer", MANGALIB_REFERER)
            .header("Accept", "application/json")
    }

    fn map_summary(m: MlManga) -> MangaSummary {
        let slug = Self::slug_of(&m);
        let title_ru = m
            .rus_name
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| m.name.clone());
        let title_en = m
            .eng_name
            .filter(|s| !s.trim().is_empty())
            .or(Some(m.name));
        let score = m
            .rating
            .and_then(|r| r.average)
            .and_then(|s| s.parse::<f64>().ok());

        MangaSummary {
            manga_key: format!("mangalib:{}", slug),
            shikimori_id: None,
            mal_id: None,
            title_ru,
            title_en,
            kind: Self::map_kind(m.kind.as_ref().and_then(|k| k.label.as_deref())),
            status: m.status.and_then(|s| s.label),
            year: Self::parse_year(m.release_date_string.as_deref()),
            chapters_total: None,
            volumes_total: None,
            score,
            poster_url: Self::cover_of(m.cover.as_ref()),
            genres: vec![],
            source_hint: Some(format!("mangalib:{}", slug)),
        }
    }

    fn map_chapters(slug_url: &str, items: Vec<MlChapter>) -> Vec<ChapterInfo> {
        let mut out = Vec::new();
        for ch in items {
            let num = ch.number.trim().parse::<f64>().unwrap_or(0.0);
            let vol = ch.volume.clone().filter(|v| !v.trim().is_empty());
            let title = ch.name.clone().filter(|n| !n.trim().is_empty());

            if ch.branches.is_empty() {
                let cref = serde_json::to_string(&MlChapterRef {
                    slug_url: slug_url.to_string(),
                    number: ch.number.clone(),
                    volume: vol.clone(),
                    branch_id: None,
                })
                .unwrap_or_default();
                out.push(ChapterInfo {
                    id: format!("ml-{}", ch.id),
                    volume: vol,
                    chapter: num,
                    chapter_label: ch.number,
                    title,
                    language: "ru".to_string(),
                    scanlation_group: None,
                    pages_count: None,
                    published_at: None,
                    chapter_ref: cref,
                });
            } else {
                for (bidx, br) in ch.branches.into_iter().enumerate() {
                    let group = br
                        .teams
                        .into_iter()
                        .map(|t| t.name)
                        .collect::<Vec<_>>()
                        .join(", ");
                    let cref = serde_json::to_string(&MlChapterRef {
                        slug_url: slug_url.to_string(),
                        number: ch.number.clone(),
                        volume: vol.clone(),
                        branch_id: br.branch_id,
                    })
                    .unwrap_or_default();
                    out.push(ChapterInfo {
                        id: format!("ml-{}-{}", ch.id, br.branch_id.unwrap_or(bidx as i64)),
                        volume: vol.clone(),
                        chapter: num,
                        chapter_label: ch.number.clone(),
                        title: title.clone(),
                        language: "ru".to_string(),
                        scanlation_group: (!group.is_empty()).then_some(group),
                        pages_count: None,
                        published_at: br.created_at,
                        chapter_ref: cref,
                    });
                }
            }
        }
        out.sort_by(|a, b| a.chapter.total_cmp(&b.chapter));
        out
    }
}

#[async_trait]
impl MangaProvider for MangaLibProvider {
    fn id(&self) -> &'static str {
        "mangalib"
    }

    fn display_name(&self) -> &'static str {
        "MangaLib"
    }

    fn image_headers(&self) -> HashMap<String, String> {
        let mut h = HashMap::new();
        h.insert("Referer".to_string(), MANGALIB_REFERER.to_string());
        h
    }

    async fn search(&self, query: &str, cfg: &ProviderConfig) -> Result<Vec<MangaSearchHit>> {
        let base = resolve_base_url(cfg, DEFAULT_BASE);
        let url = format!(
            "{}/manga?site_id[]=1&q={}",
            base,
            urlencoding::encode(query.trim())
        );
        let resp: MlListResp<MlManga> = self
            .get_req(&url)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        Ok(resp
            .data
            .into_iter()
            .map(|m| {
                let slug = Self::slug_of(&m);
                let title_ru = m
                    .rus_name
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| m.name.clone());
                let title_en = m
                    .eng_name
                    .filter(|s| !s.trim().is_empty())
                    .or(Some(m.name));
                MangaSearchHit {
                    provider_id: "mangalib".to_string(),
                    provider_name: "MangaLib".to_string(),
                    provider_manga_id: slug,
                    shikimori_id: None,
                    title_ru,
                    title_en,
                    kind: Self::map_kind(m.kind.as_ref().and_then(|k| k.label.as_deref())),
                    status: m.status.and_then(|s| s.label),
                    year: Self::parse_year(m.release_date_string.as_deref()),
                    poster_url: Self::cover_of(m.cover.as_ref()),
                    synopsis: m.summary.filter(|s| !s.trim().is_empty()),
                    genres: vec![],
                }
            })
            .collect())
    }

    async fn latest(
        &self,
        page: u32,
        _limit: u32,
        cfg: &ProviderConfig,
    ) -> Result<Vec<MangaSummary>> {
        let base = resolve_base_url(cfg, DEFAULT_BASE);
        let url = format!(
            "{}/manga?site_id[]=1&page={}&sort_by=views&sort_type=desc",
            base,
            page.max(1)
        );
        let resp: MlListResp<MlManga> = self
            .get_req(&url)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        Ok(resp.data.into_iter().map(Self::map_summary).collect())
    }

    async fn get_synopsis(
        &self,
        provider_manga_id: &str,
        cfg: &ProviderConfig,
    ) -> Result<Option<String>> {
        let base = resolve_base_url(cfg, DEFAULT_BASE);
        let url = format!(
            "{}/manga/{}?fields[]=summary",
            base,
            urlencoding::encode(provider_manga_id)
        );
        let resp: MlSingleResp<MlManga> = self
            .get_req(&url)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok(resp.data.summary.filter(|s| !s.trim().is_empty()))
    }

    async fn get_chapters(
        &self,
        provider_manga_id: &str,
        cfg: &ProviderConfig,
    ) -> Result<Vec<ChapterInfo>> {
        let base = resolve_base_url(cfg, DEFAULT_BASE);
        let url = format!(
            "{}/manga/{}/chapters",
            base,
            urlencoding::encode(provider_manga_id)
        );
        let resp: MlListResp<MlChapter> = self
            .get_req(&url)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        Ok(Self::map_chapters(provider_manga_id, resp.data))
    }

    async fn get_pages(&self, chapter_ref: &str, cfg: &ProviderConfig) -> Result<Vec<MangaPage>> {
        let cref: MlChapterRef = serde_json::from_str(chapter_ref)
            .map_err(|e| CoreError::InvalidInput(format!("Invalid MangaLib chapter_ref: {}", e)))?;
        let base = resolve_base_url(cfg, DEFAULT_BASE);
        let mut url = format!(
            "{}/manga/{}/chapter?number={}&volume={}",
            base,
            urlencoding::encode(&cref.slug_url),
            urlencoding::encode(&cref.number),
            urlencoding::encode(cref.volume.as_deref().unwrap_or("1"))
        );
        if let Some(bid) = cref.branch_id {
            url.push_str(&format!("&branch_id={}", bid));
        }

        let (img_host, resp) = tokio::join!(
            self.resolve_img_host(base),
            async {
                self.get_req(&url)
                    .send()
                    .await?
                    .error_for_status()?
                    .json::<MlSingleResp<MlChapterDetail>>()
                    .await
            }
        );
        let resp = resp?;

        let headers = self.image_headers();
        let pages: Vec<MangaPage> = resp
            .data
            .pages
            .into_iter()
            .filter_map(|p| p.url)
            .filter(|u| !u.trim().is_empty())
            .enumerate()
            .map(|(index, raw)| MangaPage {
                index,
                url: Self::resolve_page_url(&img_host, &raw),
                headers: headers.clone(),
            })
            .collect();

        if pages.is_empty() {
            return Err(CoreError::NotFound(
                "Глава недоступна (платная/лицензирована или пуста)".into(),
            ));
        }
        Ok(pages)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_mangalib_double_slash_relative_page_urls() {
        assert_eq!(
            MangaLibProvider::resolve_page_url(
                "https://img2.imglib.info",
                "//manga/jeonjijeog/chapters/632073/001.png"
            ),
            "https://img2.imglib.info/manga/jeonjijeog/chapters/632073/001.png"
        );
        assert_eq!(
            MangaLibProvider::resolve_page_url(
                "https://img2.imglib.info",
                "https://cdn.example.com/p1.webp"
            ),
            "https://cdn.example.com/p1.webp"
        );
    }

    #[test]
    fn parses_mangalib_catalog_and_chapters() {
        let list_json = r#"{
            "data": [{
                "id": 42,
                "slug_url": "42--solo-leveling",
                "name": "Solo Leveling",
                "rus_name": "Поднятие уровня в одиночку",
                "eng_name": "Solo Leveling",
                "cover": { "default": "https://cover.imglib.info/cover.jpg" },
                "rating": { "average": "9.3" },
                "releaseDateString": "2018",
                "type": { "label": "Манхва" },
                "status": { "label": "Завершён" }
            }]
        }"#;
        let parsed: MlListResp<MlManga> = serde_json::from_str(list_json).unwrap();
        let summary = MangaLibProvider::map_summary(parsed.data.into_iter().next().unwrap());
        assert_eq!(summary.manga_key, "mangalib:42--solo-leveling");
        assert_eq!(summary.kind.as_deref(), Some("manhwa"));
        assert_eq!(summary.year, Some(2018));

        let ch_json = r#"{
            "data": [{
                "id": 999,
                "volume": "1",
                "number": "1",
                "name": "Пролог",
                "branches": [{
                    "branch_id": 7,
                    "created_at": "2023-01-01",
                    "teams": [{ "name": "ReMangaTeam" }]
                }]
            }]
        }"#;
        let chs: MlListResp<MlChapter> = serde_json::from_str(ch_json).unwrap();
        let mapped = MangaLibProvider::map_chapters("42--solo-leveling", chs.data);
        assert_eq!(mapped.len(), 1);
        assert_eq!(mapped[0].chapter, 1.0);
        assert_eq!(mapped[0].scanlation_group.as_deref(), Some("ReMangaTeam"));
    }
}
