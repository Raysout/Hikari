use crate::error::{CoreError, Result};
use crate::manga::models::{ChapterInfo, MangaPage, MangaSummary};
use crate::manga::providers::{MangaProvider, MangaSearchHit};
use crate::models::ProviderConfig;
use crate::providers::resolve_base_url;
use async_trait::async_trait;
use reqwest::Client;
use serde::Deserialize;
use std::collections::HashMap;

const DEFAULT_BASE: &str = "https://api.remanga.org/api/v2";
const REMANGA_REFERER: &str = "https://remanga.org/";
const REMANGA_ORIGIN: &str = "https://remanga.org";
const REMANGA_MEDIA_HOST: &str = "https://remanga.org";

pub struct RemangaProvider {
    http: Client,
}

#[derive(Debug, Deserialize)]
struct RmListResp<T> {
    #[serde(default = "Vec::new")]
    results: Vec<T>,
}

#[derive(Debug, Deserialize)]
struct RmTitleItem {
    dir: String,
    main_name: Option<String>,
    secondary_name: Option<String>,
    #[serde(rename = "type")]
    kind: Option<RmNamed>,
    issue_year: Option<i32>,
    avg_rating: Option<f64>,
    count_chapters: Option<i32>,
    cover: Option<RmImg>,
    #[serde(default)]
    genres: Vec<RmNamed>,
}

#[derive(Debug, Deserialize)]
struct RmTitleDetail {
    description: Option<String>,
    #[serde(default)]
    branches: Vec<RmBranch>,
}

#[derive(Debug, Deserialize)]
struct RmBranch {
    id: i64,
    #[serde(default)]
    publishers: Vec<RmNamed>,
}

#[derive(Debug, Deserialize)]
struct RmNamed {
    name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RmImg {
    high: Option<String>,
    mid: Option<String>,
    low: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RmChapterItem {
    id: i64,
    tome: Option<i32>,
    chapter: Option<String>,
    name: Option<String>,
    #[serde(default)]
    is_paid: bool,
    #[serde(default)]
    is_bought: bool,
    upload_date: Option<String>,
    #[serde(default)]
    publishers: Vec<RmNamed>,
}

#[derive(Debug, Deserialize)]
struct RmChapterDetail {
    #[serde(default)]
    pages: Vec<RmPageEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum RmPageEntry {
    Single(RmPageObj),
    Chunks(Vec<RmPageObj>),
}

#[derive(Debug, Deserialize)]
struct RmPageObj {
    link: String,
}

impl RemangaProvider {
    pub fn new(http: Client) -> Self {
        Self { http }
    }

    fn base_url(cfg: &ProviderConfig) -> String {
        let raw = resolve_base_url(cfg, DEFAULT_BASE);
        if raw.ends_with("/api") {
            format!("{}/v2", raw)
        } else {
            raw.to_string()
        }
    }

    fn get_req(&self, url: &str) -> reqwest::RequestBuilder {
        self.http
            .get(url)
            .header("Referer", REMANGA_REFERER)
            .header("Origin", REMANGA_ORIGIN)
            .header("Accept", "application/json")
    }

    fn abs_media(path: &str) -> String {
        if path.starts_with("http://") || path.starts_with("https://") {
            path.to_string()
        } else if path.starts_with("//") {
            format!("https:{}", path)
        } else if path.starts_with('/') {
            format!("{}{}", REMANGA_MEDIA_HOST, path)
        } else {
            format!("{}/{}", REMANGA_MEDIA_HOST, path)
        }
    }

    fn cover_of(img: Option<&RmImg>) -> Option<String> {
        let i = img?;
        i.high
            .as_deref()
            .or(i.mid.as_deref())
            .or(i.low.as_deref())
            .filter(|s| !s.trim().is_empty())
            .map(Self::abs_media)
    }

    fn map_kind(label: Option<&str>) -> Option<String> {
        let low = label?.to_lowercase();
        if low.contains("манхва") || low.contains("manhwa") {
            Some("manhwa".to_string())
        } else if low.contains("маньхуа") || low.contains("manhua") {
            Some("manhua".to_string())
        } else {
            Some("manga".to_string())
        }
    }

    fn map_summary(m: RmTitleItem) -> MangaSummary {
        let title_ru = m
            .main_name
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| m.dir.clone());
        let genres = m
            .genres
            .into_iter()
            .filter_map(|g| g.name)
            .take(6)
            .collect();

        MangaSummary {
            manga_key: format!("remanga:{}", m.dir),
            shikimori_id: None,
            mal_id: None,
            title_ru,
            title_en: m.secondary_name.filter(|s| !s.trim().is_empty()),
            kind: Self::map_kind(m.kind.as_ref().and_then(|k| k.name.as_deref())),
            status: None,
            year: m.issue_year,
            chapters_total: m.count_chapters,
            volumes_total: None,
            score: m.avg_rating,
            poster_url: Self::cover_of(m.cover.as_ref()),
            genres,
            source_hint: Some(format!("remanga:{}", m.dir)),
        }
    }

    fn flatten_pages(entries: Vec<RmPageEntry>, headers: &HashMap<String, String>) -> Vec<MangaPage> {
        let mut urls = Vec::new();
        for entry in entries {
            match entry {
                RmPageEntry::Single(obj) => {
                    if !obj.link.trim().is_empty() {
                        urls.push(Self::abs_media(&obj.link));
                    }
                }
                RmPageEntry::Chunks(list) => {
                    for obj in list {
                        if !obj.link.trim().is_empty() {
                            urls.push(Self::abs_media(&obj.link));
                        }
                    }
                }
            }
        }
        urls.into_iter()
            .enumerate()
            .map(|(index, url)| MangaPage {
                index,
                url,
                headers: headers.clone(),
            })
            .collect()
    }
}

#[async_trait]
impl MangaProvider for RemangaProvider {
    fn id(&self) -> &'static str {
        "remanga"
    }

    fn display_name(&self) -> &'static str {
        "Remanga"
    }

    fn image_headers(&self) -> HashMap<String, String> {
        let mut h = HashMap::new();
        h.insert("Referer".to_string(), REMANGA_REFERER.to_string());
        h
    }

    async fn search(&self, query: &str, cfg: &ProviderConfig) -> Result<Vec<MangaSearchHit>> {
        let base = Self::base_url(cfg);
        let url = format!(
            "{}/search/?query={}&count=24&page=1",
            base,
            urlencoding::encode(query.trim())
        );
        let resp: RmListResp<RmTitleItem> = self
            .get_req(&url)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        Ok(resp
            .results
            .into_iter()
            .map(|m| {
                let title_ru = m
                    .main_name
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| m.dir.clone());
                let genres = m
                    .genres
                    .into_iter()
                    .filter_map(|g| g.name)
                    .take(6)
                    .collect();
                MangaSearchHit {
                    provider_id: "remanga".to_string(),
                    provider_name: "Remanga".to_string(),
                    provider_manga_id: m.dir,
                    shikimori_id: None,
                    title_ru,
                    title_en: m.secondary_name.filter(|s| !s.trim().is_empty()),
                    kind: Self::map_kind(m.kind.as_ref().and_then(|k| k.name.as_deref())),
                    status: None,
                    year: m.issue_year,
                    poster_url: Self::cover_of(m.cover.as_ref()),
                    synopsis: None,
                    genres,
                }
            })
            .collect())
    }

    async fn latest(
        &self,
        page: u32,
        limit: u32,
        cfg: &ProviderConfig,
    ) -> Result<Vec<MangaSummary>> {
        let base = Self::base_url(cfg);
        let url = format!(
            "{}/search/catalog/?ordering=-rating&page={}&count={}",
            base,
            page.max(1),
            limit.clamp(1, 40)
        );
        let resp: RmListResp<RmTitleItem> = self
            .get_req(&url)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        Ok(resp.results.into_iter().map(Self::map_summary).collect())
    }

    async fn get_synopsis(
        &self,
        provider_manga_id: &str,
        cfg: &ProviderConfig,
    ) -> Result<Option<String>> {
        let base = Self::base_url(cfg);
        let url = format!("{}/titles/{}/", base, urlencoding::encode(provider_manga_id));
        let detail: RmTitleDetail = self
            .get_req(&url)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok(detail.description.filter(|s| !s.trim().is_empty()))
    }

    async fn get_chapters(
        &self,
        provider_manga_id: &str,
        cfg: &ProviderConfig,
    ) -> Result<Vec<ChapterInfo>> {
        let base = Self::base_url(cfg);
        let detail_url = format!("{}/titles/{}/", base, urlencoding::encode(provider_manga_id));
        let detail: RmTitleDetail = self
            .get_req(&detail_url)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        let Some(branch) = detail.branches.first() else {
            return Ok(vec![]);
        };
        let default_group = branch
            .publishers
            .first()
            .and_then(|p| p.name.clone());

        let ch_url = format!(
            "{}/titles/chapters/?branch_id={}&ordering=index&count=500&page=1",
            base, branch.id
        );
        let resp: RmListResp<RmChapterItem> = self
            .get_req(&ch_url)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        let mut chapters: Vec<ChapterInfo> = resp
            .results
            .into_iter()
            .filter(|c| !c.is_paid || c.is_bought)
            .map(|c| {
                let label = c
                    .chapter
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "0".to_string());
                let num = label.parse::<f64>().unwrap_or(0.0);
                let group = c
                    .publishers
                    .first()
                    .and_then(|p| p.name.clone())
                    .or_else(|| default_group.clone());
                ChapterInfo {
                    id: format!("rm-{}", c.id),
                    volume: c.tome.map(|v| v.to_string()),
                    chapter: num,
                    chapter_label: label,
                    title: c.name.filter(|s| !s.trim().is_empty()),
                    language: "ru".to_string(),
                    scanlation_group: group,
                    pages_count: None,
                    published_at: c.upload_date,
                    chapter_ref: c.id.to_string(),
                }
            })
            .collect();

        chapters.sort_by(|a, b| a.chapter.total_cmp(&b.chapter));
        Ok(chapters)
    }

    async fn get_pages(&self, chapter_ref: &str, cfg: &ProviderConfig) -> Result<Vec<MangaPage>> {
        let base = Self::base_url(cfg);
        let url = format!(
            "{}/titles/chapters/{}/",
            base,
            urlencoding::encode(chapter_ref)
        );
        let detail: RmChapterDetail = self
            .get_req(&url)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        let headers = self.image_headers();
        let pages = Self::flatten_pages(detail.pages, &headers);
        if pages.is_empty() {
            return Err(CoreError::NotFound("Remanga returned 0 pages".into()));
        }
        Ok(pages)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_remanga_nested_and_flat_pages() {
        let json = r#"{
            "pages": [
                { "link": "https://img.remanga.org/p1.webp" },
                [
                    { "link": "/media/p2a.webp" },
                    { "link": "/media/p2b.webp" }
                ]
            ]
        }"#;
        let parsed: RmChapterDetail = serde_json::from_str(json).unwrap();
        let pages = RemangaProvider::flatten_pages(parsed.pages, &HashMap::new());
        assert_eq!(pages.len(), 3);
        assert_eq!(pages[0].url, "https://img.remanga.org/p1.webp");
        assert_eq!(pages[1].url, "https://remanga.org/media/p2a.webp");
        assert_eq!(pages[2].index, 2);
    }
}
