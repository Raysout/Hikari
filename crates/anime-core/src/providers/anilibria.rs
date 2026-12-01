use crate::error::{CoreError, Result};
use crate::models::{
    AnimeSummary, EpisodeInfo, ProviderConfig, SkipSegment, StreamFormat, StreamOption,
    VoiceoverKind, VoiceoverOption,
};
use crate::providers::{resolve_base_url, AnimeProvider, ProviderSearchHit};
use async_trait::async_trait;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

const DEFAULT_BASE: &str = "https://anilibria.top/api/v1";
const ORIGIN: &str = "https://anilibria.top";

pub struct AniLibriaProvider {
    http: Client,
}

#[derive(Debug, Deserialize)]
struct CatalogResponse {
    data: Vec<ReleaseItem>,
}

#[derive(Debug, Deserialize)]
struct ReleaseItem {
    id: i64,
    name: ReleaseName,
    year: Option<i32>,
    #[serde(default)]
    episodes_total: Option<i32>,
    shikimori: Option<ExternalRef>,
    mal: Option<ExternalRef>,
    poster: Option<PosterObj>,
    #[serde(default)]
    genres: Vec<GenreObj>,
    #[serde(rename = "type")]
    type_field: Option<TypeObj>,
    #[serde(default)]
    is_ongoing: Option<bool>,
    #[serde(default)]
    episodes: Vec<ReleaseEpisode>,
}

#[derive(Debug, Deserialize)]
struct ReleaseName {
    main: String,
    english: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ExternalRef {
    id: i64,
    rating: Option<f64>,
}

#[derive(Debug, Deserialize)]
struct PosterObj {
    src: Option<String>,
    preview: Option<String>,
    optimized: Option<Box<PosterObj>>,
}

#[derive(Debug, Deserialize)]
struct GenreObj {
    name: String,
}

#[derive(Debug, Deserialize)]
struct TypeObj {
    value: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ReleaseEpisode {
    name: Option<String>,
    ordinal: f64,
    opening: Option<SegmentObj>,
    ending: Option<SegmentObj>,
    preview: Option<PosterObj>,
    hls_480: Option<String>,
    hls_720: Option<String>,
    hls_1080: Option<String>,
    duration: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct SegmentObj {
    start: Option<i64>,
    stop: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize)]
struct AniLibriaEpisodeRef {
    hls_1080: Option<String>,
    hls_720: Option<String>,
    hls_480: Option<String>,
}

impl AniLibriaProvider {
    pub fn new(http: Client) -> Self {
        Self { http }
    }

    fn abs_poster(poster: Option<&PosterObj>) -> Option<String> {
        let p = poster?;
        let raw = p
            .preview
            .as_deref()
            .or(p.src.as_deref())
            .or_else(|| {
                p.optimized
                    .as_deref()
                    .and_then(|o| o.preview.as_deref().or(o.src.as_deref()))
            })?;
        if raw.starts_with("http://") || raw.starts_with("https://") {
            Some(raw.to_string())
        } else {
            Some(format!("{}{}", ORIGIN, raw))
        }
    }

    pub fn parse_release_json(json: &str) -> Result<Vec<VoiceoverOption>> {
        let item: ReleaseItem = serde_json::from_str(json)?;
        Ok(Self::map_voiceovers(item.episodes))
    }

    fn map_voiceovers(episodes: Vec<ReleaseEpisode>) -> Vec<VoiceoverOption> {
        let mut mapped = Vec::with_capacity(episodes.len());
        for ep in episodes {
            let hls_1080 = ep.hls_1080.filter(|u| !u.is_empty());
            let hls_720 = ep.hls_720.filter(|u| !u.is_empty());
            let hls_480 = ep.hls_480.filter(|u| !u.is_empty());
            if hls_1080.is_none() && hls_720.is_none() && hls_480.is_none() {
                continue;
            }
            let ref_payload = AniLibriaEpisodeRef {
                hls_1080,
                hls_720,
                hls_480,
            };
            let Ok(episode_ref) = serde_json::to_string(&ref_payload) else {
                continue;
            };
            let opening = ep.opening.and_then(|s| match (s.start, s.stop) {
                (Some(start), Some(stop)) if stop > start => Some(SkipSegment { start, stop }),
                _ => None,
            });
            let ending = ep.ending.and_then(|s| match (s.start, s.stop) {
                (Some(start), Some(stop)) if stop > start => Some(SkipSegment { start, stop }),
                _ => None,
            });
            mapped.push(EpisodeInfo {
                number: ep.ordinal,
                title: ep.name,
                episode_ref,
                preview_url: Self::abs_poster(ep.preview.as_ref()),
                duration_sec: ep.duration,
                opening,
                ending,
            });
        }
        if mapped.is_empty() {
            return vec![];
        }
        vec![VoiceoverOption {
            id: "anilibria".to_string(),
            name: "AniLibria".to_string(),
            kind: VoiceoverKind::Dub,
            episodes: mapped,
        }]
    }
}

#[async_trait]
impl AnimeProvider for AniLibriaProvider {
    fn id(&self) -> &'static str {
        "anilibria"
    }

    fn display_name(&self) -> &'static str {
        "AniLibria / AniLiberty"
    }

    async fn search(&self, query: &str, cfg: &ProviderConfig) -> Result<Vec<ProviderSearchHit>> {
        let url = format!(
            "{}/app/search/releases?query={}",
            resolve_base_url(cfg, DEFAULT_BASE),
            urlencoding::encode(query.trim())
        );
        let items: Vec<ReleaseItem> = self
            .http
            .get(&url)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        Ok(items
            .into_iter()
            .map(|r| ProviderSearchHit {
                provider_id: self.id().to_string(),
                provider_name: self.display_name().to_string(),
                provider_anime_id: r.id.to_string(),
                shikimori_id: r.shikimori.as_ref().map(|s| s.id),
                title: r.name.main,
                title_en: r.name.english,
                poster_url: Self::abs_poster(r.poster.as_ref()),
                year: r.year,
                episodes_total: r.episodes_total,
            })
            .collect())
    }

    async fn latest(
        &self,
        page: u32,
        limit: u32,
        cfg: &ProviderConfig,
    ) -> Result<Vec<AnimeSummary>> {
        let url = format!(
            "{}/anime/catalog/releases?page={}&limit={}",
            resolve_base_url(cfg, DEFAULT_BASE),
            page.max(1),
            limit.clamp(1, 50)
        );
        let resp: CatalogResponse = self
            .http
            .get(&url)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        Ok(resp
            .data
            .into_iter()
            .map(|r| {
                let shiki_id = r.shikimori.as_ref().map(|s| s.id);
                let score = r.shikimori.as_ref().and_then(|s| s.rating);
                let anime_key = shiki_id
                    .map(|id| format!("shiki:{}", id))
                    .unwrap_or_else(|| format!("anilibria:{}", r.id));
                AnimeSummary {
                    anime_key,
                    shikimori_id: shiki_id,
                    mal_id: r.mal.map(|m| m.id),
                    title_ru: r.name.main,
                    title_en: r.name.english,
                    kind: r.type_field.and_then(|t| t.value),
                    status: r.is_ongoing.map(|o| {
                        if o { "ongoing".to_string() } else { "released".to_string() }
                    }),
                    year: r.year,
                    episodes_total: r.episodes_total,
                    score,
                    poster_url: Self::abs_poster(r.poster.as_ref()),
                    genres: r.genres.into_iter().map(|g| g.name).collect(),
                    source_hint: Some(format!("anilibria:{}", r.id)),
                }
            })
            .collect())
    }

    async fn get_voiceovers(
        &self,
        provider_anime_id: &str,
        cfg: &ProviderConfig,
    ) -> Result<Vec<VoiceoverOption>> {
        let url = format!(
            "{}/anime/releases/{}",
            resolve_base_url(cfg, DEFAULT_BASE),
            urlencoding::encode(provider_anime_id)
        );
        let item: ReleaseItem = self
            .http
            .get(&url)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok(Self::map_voiceovers(item.episodes))
    }

    async fn get_streams(
        &self,
        episode_ref: &str,
        _cfg: &ProviderConfig,
    ) -> Result<Vec<StreamOption>> {
        let data: AniLibriaEpisodeRef = serde_json::from_str(episode_ref).map_err(|e| {
            CoreError::Provider {
                provider: "anilibria".into(),
                message: format!("Invalid episode_ref: {}", e),
            }
        })?;
        let mut streams = Vec::new();
        for (quality, height, url_opt) in [
            ("1080p", 1080, data.hls_1080),
            ("720p", 720, data.hls_720),
            ("480p", 480, data.hls_480),
        ] {
            if let Some(url) = url_opt.filter(|u| !u.is_empty()) {
                streams.push(StreamOption {
                    quality: quality.to_string(),
                    height,
                    url,
                    format: StreamFormat::Hls,
                    headers: HashMap::new(),
                    subtitles_url: None,
                });
            }
        }
        Ok(streams)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_anilibria_release_fixture() {
        let fixture = r#"{
            "id": 10323,
            "name": { "main": "Тест Аниме", "english": "Test Anime" },
            "type": { "value": "TV" },
            "episodes": [
                {
                    "name": "Серия 1",
                    "ordinal": 1,
                    "opening": { "start": 80, "stop": 170 },
                    "ending": { "start": 1325, "stop": 1415 },
                    "hls_480": "https://cache.libria.fun/480.m3u8",
                    "hls_720": "https://cache.libria.fun/720.m3u8",
                    "hls_1080": "https://cache.libria.fun/1080.m3u8",
                    "duration": 1420
                },
                {
                    "name": "Анонс",
                    "ordinal": 2,
                    "hls_480": null,
                    "hls_720": "",
                    "hls_1080": null
                }
            ]
        }"#;
        let item: ReleaseItem = serde_json::from_str(fixture).unwrap();
        assert_eq!(item.type_field.and_then(|t| t.value).as_deref(), Some("TV"));
        let voices = AniLibriaProvider::map_voiceovers(item.episodes);
        assert_eq!(voices.len(), 1);
        assert_eq!(voices[0].episodes.len(), 1);
        assert_eq!(voices[0].episodes[0].opening.unwrap().start, 80);
    }
}
