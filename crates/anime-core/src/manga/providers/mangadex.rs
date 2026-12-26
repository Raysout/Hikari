use crate::error::{CoreError, Result};
use crate::manga::models::{ChapterInfo, MangaPage, MangaSummary};
use crate::manga::providers::{MangaProvider, MangaSearchHit};
use crate::models::ProviderConfig;
use crate::providers::resolve_base_url;
use async_trait::async_trait;
use reqwest::Client;
use serde::Deserialize;
use std::collections::HashMap;

const DEFAULT_BASE: &str = "https://api.mangadex.org";
const MANGADEX_UPLOADS: &str = "https://uploads.mangadex.org";
const MANGADEX_REFERER: &str = "https://mangadex.org/";

pub struct MangaDexProvider {
    http: Client,
}

#[derive(Debug, Deserialize)]
struct MdListResp<T> {
    #[serde(default = "Vec::new")]
    data: Vec<T>,
    #[serde(default)]
    total: usize,
}

#[derive(Debug, Deserialize)]
struct MdSingleResp<T> {
    data: T,
}

#[derive(Debug, Deserialize)]
struct MdManga {
    id: String,
    attributes: MdMangaAttr,
    #[serde(default)]
    relationships: Vec<MdRelationship>,
}

#[derive(Debug, Deserialize)]
struct MdMangaAttr {
    #[serde(default)]
    title: HashMap<String, String>,
    #[serde(default, rename = "altTitles")]
    alt_titles: Vec<HashMap<String, String>>,
    #[serde(default)]
    description: HashMap<String, String>,
    #[serde(rename = "originalLanguage")]
    original_language: Option<String>,
    status: Option<String>,
    year: Option<i32>,
    #[serde(default)]
    tags: Vec<MdTag>,
}

#[derive(Debug, Deserialize)]
struct MdTag {
    attributes: MdTagAttr,
}

#[derive(Debug, Deserialize)]
struct MdTagAttr {
    #[serde(default)]
    name: HashMap<String, String>,
}

#[derive(Debug, Deserialize)]
struct MdRelationship {
    #[serde(rename = "type")]
    rel_type: String,
    attributes: Option<MdRelAttr>,
}

#[derive(Debug, Deserialize)]
struct MdRelAttr {
    #[serde(rename = "fileName")]
    file_name: Option<String>,
    name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct MdChapter {
    id: String,
    attributes: MdChapterAttr,
    #[serde(default)]
    relationships: Vec<MdRelationship>,
}

#[derive(Debug, Deserialize)]
struct MdChapterAttr {
    volume: Option<String>,
    chapter: Option<String>,
    title: Option<String>,
    #[serde(rename = "translatedLanguage")]
    translated_language: Option<String>,
    #[serde(default)]
    pages: i32,
    #[serde(rename = "externalUrl")]
    external_url: Option<String>,
    #[serde(rename = "publishAt")]
    publish_at: Option<String>,
}

#[derive(Debug, Deserialize)]
struct MdAtHomeResp {
    #[serde(rename = "baseUrl")]
    base_url: String,
    chapter: MdAtHomeChapter,
}

#[derive(Debug, Deserialize)]
struct MdAtHomeChapter {
    hash: String,
    #[serde(default)]
    data: Vec<String>,
    #[serde(default, rename = "dataSaver")]
    data_saver: Vec<String>,
}

impl MangaDexProvider {
    pub fn new(http: Client) -> Self {
        Self { http }
    }

    fn pick_titles(attr: &MdMangaAttr) -> (String, Option<String>) {
        let mut ru: Option<String> = attr.title.get("ru").cloned();
        let mut en: Option<String> = attr
            .title
            .get("en")
            .or_else(|| attr.title.get("ja-ro"))
            .cloned();

        for alt in &attr.alt_titles {
            if ru.is_none() {
                if let Some(v) = alt.get("ru") {
                    if !v.trim().is_empty() {
                        ru = Some(v.clone());
                    }
                }
            }
            if en.is_none() {
                if let Some(v) = alt.get("en").or_else(|| alt.get("ja-ro")) {
                    if !v.trim().is_empty() {
                        en = Some(v.clone());
                    }
                }
            }
        }

        let fallback = attr
            .title
            .values()
            .find(|v| !v.trim().is_empty())
            .cloned()
            .unwrap_or_else(|| "Untitled".to_string());

        let title_ru = ru.or_else(|| en.clone()).unwrap_or(fallback);
        (title_ru, en)
    }

    fn pick_synopsis(attr: &MdMangaAttr) -> Option<String> {
        attr.description
            .get("ru")
            .or_else(|| attr.description.get("en"))
            .or_else(|| attr.description.values().next())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }

    fn infer_kind(orig_lang: Option<&str>) -> String {
        match orig_lang {
            Some("ko") => "manhwa".to_string(),
            Some("zh") | Some("zh-hk") => "manhua".to_string(),
            _ => "manga".to_string(),
        }
    }

    fn cover_url(manga_id: &str, rels: &[MdRelationship]) -> Option<String> {
        rels.iter()
            .find(|r| r.rel_type == "cover_art")
            .and_then(|r| r.attributes.as_ref())
            .and_then(|a| a.file_name.as_deref())
            .filter(|f| !f.trim().is_empty())
            .map(|f| format!("{}/covers/{}/{}.512.jpg", MANGADEX_UPLOADS, manga_id, f))
    }

    fn extract_genres(tags: &[MdTag]) -> Vec<String> {
        tags.iter()
            .filter_map(|t| {
                t.attributes
                    .name
                    .get("ru")
                    .or_else(|| t.attributes.name.get("en"))
                    .cloned()
            })
            .take(6)
            .collect()
    }

    fn map_summary(m: MdManga) -> MangaSummary {
        let (title_ru, title_en) = Self::pick_titles(&m.attributes);
        let poster_url = Self::cover_url(&m.id, &m.relationships);
        let genres = Self::extract_genres(&m.attributes.tags);
        let kind = Some(Self::infer_kind(m.attributes.original_language.as_deref()));

        MangaSummary {
            manga_key: format!("mangadex:{}", m.id),
            shikimori_id: None,
            mal_id: None,
            title_ru,
            title_en,
            kind,
            status: m.attributes.status,
            year: m.attributes.year,
            chapters_total: None,
            volumes_total: None,
            score: None,
            poster_url,
            genres,
            source_hint: Some(format!("mangadex:{}", m.id)),
        }
    }

    fn map_search_hit(m: MdManga) -> MangaSearchHit {
        let (title_ru, title_en) = Self::pick_titles(&m.attributes);
        let poster_url = Self::cover_url(&m.id, &m.relationships);
        let synopsis = Self::pick_synopsis(&m.attributes);
        let genres = Self::extract_genres(&m.attributes.tags);
        let kind = Some(Self::infer_kind(m.attributes.original_language.as_deref()));

        MangaSearchHit {
            provider_id: "mangadex".to_string(),
            provider_name: "MangaDex".to_string(),
            provider_manga_id: m.id,
            shikimori_id: None,
            title_ru,
            title_en,
            kind,
            status: m.attributes.status,
            year: m.attributes.year,
            poster_url,
            synopsis,
            genres,
        }
    }

    fn map_chapter(ch: MdChapter) -> Option<ChapterInfo> {
        if ch.attributes.external_url.is_some() || ch.attributes.pages <= 0 {
            return None;
        }
        let chapter_label = ch
            .attributes
            .chapter
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "0".to_string());
        let chapter_num = chapter_label.parse::<f64>().unwrap_or(0.0);
        let group = ch
            .relationships
            .iter()
            .find(|r| r.rel_type == "scanlation_group")
            .and_then(|r| r.attributes.as_ref())
            .and_then(|a| a.name.clone());

        Some(ChapterInfo {
            id: ch.id.clone(),
            volume: ch.attributes.volume.filter(|v| !v.trim().is_empty()),
            chapter: chapter_num,
            chapter_label,
            title: ch.attributes.title.filter(|t| !t.trim().is_empty()),
            language: ch
                .attributes
                .translated_language
                .unwrap_or_else(|| "en".to_string()),
            scanlation_group: group,
            pages_count: Some(ch.attributes.pages),
            published_at: ch.attributes.publish_at,
            chapter_ref: ch.id,
        })
    }
}

#[async_trait]
impl MangaProvider for MangaDexProvider {
    fn id(&self) -> &'static str {
        "mangadex"
    }

    fn display_name(&self) -> &'static str {
        "MangaDex"
    }

    fn image_headers(&self) -> HashMap<String, String> {
        let mut h = HashMap::new();
        h.insert("Referer".to_string(), MANGADEX_REFERER.to_string());
        h
    }

    async fn search(&self, query: &str, cfg: &ProviderConfig) -> Result<Vec<MangaSearchHit>> {
        let base = resolve_base_url(cfg, DEFAULT_BASE);
        let url = format!(
            "{}/manga?title={}&limit=24&includes[]=cover_art&order[relevance]=desc&contentRating[]=safe&contentRating[]=suggestive&hasAvailableChapters=true",
            base,
            urlencoding::encode(query.trim())
        );

        let resp: MdListResp<MdManga> = self
            .http
            .get(&url)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        Ok(resp.data.into_iter().map(Self::map_search_hit).collect())
    }

    async fn latest(
        &self,
        page: u32,
        limit: u32,
        cfg: &ProviderConfig,
    ) -> Result<Vec<MangaSummary>> {
        let base = resolve_base_url(cfg, DEFAULT_BASE);
        let clamped_limit = limit.clamp(1, 50);
        let offset = page.saturating_sub(1) * clamped_limit;
        let url = format!(
            "{}/manga?limit={}&offset={}&includes[]=cover_art&order[followedCount]=desc&contentRating[]=safe&contentRating[]=suggestive&hasAvailableChapters=true&availableTranslatedLanguage[]=ru&availableTranslatedLanguage[]=en",
            base, clamped_limit, offset
        );

        let resp: MdListResp<MdManga> = self
            .http
            .get(&url)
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
        let url = format!("{}/manga/{}", base, urlencoding::encode(provider_manga_id));
        let resp: MdSingleResp<MdManga> = self
            .http
            .get(&url)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok(Self::pick_synopsis(&resp.data.attributes))
    }

    async fn get_chapters(
        &self,
        provider_manga_id: &str,
        cfg: &ProviderConfig,
    ) -> Result<Vec<ChapterInfo>> {
        let base = resolve_base_url(cfg, DEFAULT_BASE);
        let mut all = Vec::new();
        let mut offset = 0usize;
        let page_limit = 500usize;

        for _ in 0..3 {
            let url = format!(
                "{}/manga/{}/feed?limit={}&offset={}&order[chapter]=asc&translatedLanguage[]=ru&translatedLanguage[]=en&includes[]=scanlation_group&contentRating[]=safe&contentRating[]=suggestive&contentRating[]=erotica&includeEmptyPages=0&includeExternalUrl=0",
                base,
                urlencoding::encode(provider_manga_id),
                page_limit,
                offset
            );
            let resp: MdListResp<MdChapter> = self
                .http
                .get(&url)
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;

            let fetched = resp.data.len();
            all.extend(resp.data.into_iter().filter_map(Self::map_chapter));
            offset += fetched;
            if fetched < page_limit || offset >= resp.total {
                break;
            }
        }

        all.sort_by(|a, b| {
            a.chapter
                .partial_cmp(&b.chapter)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.language.cmp(&b.language))
        });

        Ok(all)
    }

    async fn get_pages(&self, chapter_ref: &str, cfg: &ProviderConfig) -> Result<Vec<MangaPage>> {
        let base = resolve_base_url(cfg, DEFAULT_BASE);
        let url = format!(
            "{}/at-home/server/{}",
            base,
            urlencoding::encode(chapter_ref)
        );
        let resp: MdAtHomeResp = self
            .http
            .get(&url)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        let (mode_dir, files) = if !resp.chapter.data.is_empty() {
            ("data", resp.chapter.data)
        } else if !resp.chapter.data_saver.is_empty() {
            ("data-saver", resp.chapter.data_saver)
        } else {
            return Err(CoreError::NotFound(format!(
                "No pages found for chapter {}",
                chapter_ref
            )));
        };

        let base_host = resp.base_url.trim_end_matches('/');
        let headers = self.image_headers();

        let pages = files
            .into_iter()
            .enumerate()
            .map(|(index, file)| MangaPage {
                index,
                url: format!("{}/{}/{}/{}", base_host, mode_dir, resp.chapter.hash, file),
                headers: headers.clone(),
            })
            .collect();

        Ok(pages)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mangadex_manga_and_chapter_payloads() {
        let manga_json = r#"{
            "data": [{
                "id": "a96676e5-8ae2-425e-b549-7f15dd34a6d8",
                "attributes": {
                    "title": { "en": "Komi Can't Communicate" },
                    "altTitles": [{ "ru": "У Коми проблемы с общением" }],
                    "description": { "ru": "Комедия о школе" },
                    "originalLanguage": "ja",
                    "status": "ongoing",
                    "year": 2016,
                    "tags": [{ "attributes": { "name": { "en": "Comedy" } } }]
                },
                "relationships": [
                    { "type": "cover_art", "attributes": { "fileName": "cover.jpg" } }
                ]
            }],
            "total": 1
        }"#;

        let parsed: MdListResp<MdManga> = serde_json::from_str(manga_json).unwrap();
        let summary = MangaDexProvider::map_summary(parsed.data.into_iter().next().unwrap());
        assert_eq!(summary.manga_key, "mangadex:a96676e5-8ae2-425e-b549-7f15dd34a6d8");
        assert_eq!(summary.title_ru, "У Коми проблемы с общением");
        assert_eq!(summary.title_en.as_deref(), Some("Komi Can't Communicate"));
        assert_eq!(summary.kind.as_deref(), Some("manga"));
        assert!(summary.poster_url.unwrap().ends_with("/cover.jpg.512.jpg"));

        let ch_json = r#"{
            "id": "ch-1",
            "attributes": {
                "volume": "1",
                "chapter": "12.5",
                "title": "Extra",
                "translatedLanguage": "ru",
                "pages": 18,
                "externalUrl": null,
                "publishAt": "2024-01-01T00:00:00Z"
            },
            "relationships": [
                { "type": "scanlation_group", "attributes": { "name": "Team RU" } }
            ]
        }"#;
        let ch: MdChapter = serde_json::from_str(ch_json).unwrap();
        let info = MangaDexProvider::map_chapter(ch).unwrap();
        assert_eq!(info.chapter, 12.5);
        assert_eq!(info.language, "ru");
        assert_eq!(info.scanlation_group.as_deref(), Some("Team RU"));
    }
}
