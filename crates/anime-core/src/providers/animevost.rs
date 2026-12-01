use crate::error::{CoreError, Result};
use crate::models::{
    AnimeSummary, EpisodeInfo, ProviderConfig, StreamFormat, StreamOption, VoiceoverKind,
    VoiceoverOption,
};
use crate::providers::{resolve_base_url, AnimeProvider, ProviderSearchHit};
use async_trait::async_trait;
use regex::Regex;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

const DEFAULT_BASE: &str = "https://api.animevost.org/v1";

pub struct AnimeVostProvider {
    http: Client,
}

#[derive(Debug, Deserialize)]
struct AvListResp {
    #[serde(default)]
    data: Vec<AvAnime>,
}

#[derive(Debug, Deserialize)]
struct AvAnime {
    id: i64,
    title: String,
    year: Option<String>,
    genre: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    #[serde(rename = "urlImagePreview")]
    poster: Option<String>,
    rating: Option<f64>,
    votes: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct AvPlaylistItem {
    name: String,
    hd: Option<String>,
    std: Option<String>,
    preview: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct AvEpisodeRef {
    hd: Option<String>,
    std: Option<String>,
}

impl AnimeVostProvider {
    pub fn new(http: Client) -> Self {
        Self { http }
    }

    fn split_title(raw: &str) -> (String, Option<String>) {
        let cleaned = raw
            .split('[')
            .next()
            .unwrap_or(raw)
            .trim();
        if let Some((ru, en)) = cleaned.split_once('/') {
            (ru.trim().to_string(), Some(en.trim().to_string()))
        } else {
            (cleaned.to_string(), None)
        }
    }

    pub fn parse_playlist_json(json: &str) -> Result<Vec<VoiceoverOption>> {
        let items: Vec<AvPlaylistItem> = serde_json::from_str(json)?;
        let num_re = Regex::new(r"(\d+(?:\.\d+)?)").expect("valid regex");
        let mut episodes = Vec::with_capacity(items.len());
        for (idx, item) in items.into_iter().enumerate() {
            let number = num_re
                .captures(&item.name)
                .and_then(|c| c.get(1))
                .and_then(|m| m.as_str().parse::<f64>().ok())
                .unwrap_or((idx + 1) as f64);
            let ref_json = serde_json::to_string(&AvEpisodeRef {
                hd: item.hd,
                std: item.std,
            })?;
            episodes.push(EpisodeInfo {
                number,
                title: Some(item.name),
                episode_ref: ref_json,
                preview_url: item.preview,
                duration_sec: None,
                opening: None,
                ending: None,
            });
        }
        episodes.sort_by(|a, b| a.number.total_cmp(&b.number));
        if episodes.is_empty() {
            return Ok(vec![]);
        }
        Ok(vec![VoiceoverOption {
            id: "animevost".to_string(),
            name: "AnimeVost".to_string(),
            kind: VoiceoverKind::Dub,
            episodes,
        }])
    }
}

#[async_trait]
impl AnimeProvider for AnimeVostProvider {
    fn id(&self) -> &'static str {
        "animevost"
    }

    fn display_name(&self) -> &'static str {
        "AnimeVost"
    }

    async fn search(&self, query: &str, cfg: &ProviderConfig) -> Result<Vec<ProviderSearchHit>> {
        let url = format!("{}/search", resolve_base_url(cfg, DEFAULT_BASE));
        let resp: AvListResp = self
            .http
            .post(&url)
            .form(&[("name", query.trim())])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        Ok(resp
            .data
            .into_iter()
            .map(|a| {
                let (title_ru, title_en) = Self::split_title(&a.title);
                ProviderSearchHit {
                    provider_id: self.id().to_string(),
                    provider_name: self.display_name().to_string(),
                    provider_anime_id: a.id.to_string(),
                    shikimori_id: None,
                    title: title_ru,
                    title_en,
                    poster_url: a.poster,
                    year: a.year.and_then(|y| y.parse::<i32>().ok()),
                    episodes_total: None,
                }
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
            "{}/last?page={}&quantity={}",
            resolve_base_url(cfg, DEFAULT_BASE),
            page.max(1),
            limit.clamp(1, 50)
        );
        let resp: AvListResp = self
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
            .map(|a| {
                let (title_ru, title_en) = Self::split_title(&a.title);
                let score = match (a.rating, a.votes) {
                    (Some(r), Some(v)) if v > 0 => Some(((r / v as f64) * 2.0 * 100.0).round() / 100.0),
                    _ => None,
                };
                let genres = a
                    .genre
                    .unwrap_or_default()
                    .split(',')
                    .map(|g| g.trim().to_string())
                    .filter(|g| !g.is_empty())
                    .collect();
                AnimeSummary {
                    anime_key: format!("animevost:{}", a.id),
                    shikimori_id: None,
                    mal_id: None,
                    title_ru,
                    title_en,
                    kind: a.kind,
                    status: None,
                    year: a.year.and_then(|y| y.parse::<i32>().ok()),
                    episodes_total: None,
                    score,
                    poster_url: a.poster,
                    genres,
                    source_hint: Some(format!("animevost:{}", a.id)),
                }
            })
            .collect())
    }

    async fn get_voiceovers(
        &self,
        provider_anime_id: &str,
        cfg: &ProviderConfig,
    ) -> Result<Vec<VoiceoverOption>> {
        let url = format!("{}/playlist", resolve_base_url(cfg, DEFAULT_BASE));
        let text = self
            .http
            .post(&url)
            .form(&[("id", provider_anime_id)])
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?;
        Self::parse_playlist_json(&text)
    }

    async fn get_streams(
        &self,
        episode_ref: &str,
        _cfg: &ProviderConfig,
    ) -> Result<Vec<StreamOption>> {
        let data: AvEpisodeRef = serde_json::from_str(episode_ref).map_err(|e| {
            CoreError::Provider {
                provider: "animevost".into(),
                message: format!("Invalid episode_ref: {}", e),
            }
        })?;
        let mut streams = Vec::new();
        for (quality, height, url_opt) in [("720p", 720, data.hd), ("480p", 480, data.std)] {
            if let Some(url) = url_opt.filter(|u| !u.is_empty()) {
                streams.push(StreamOption {
                    quality: quality.to_string(),
                    height,
                    url,
                    format: StreamFormat::Mp4,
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
    fn parses_animevost_playlist_fixture() {
        let fixture = r#"[
            {"name":"1 серия","hd":"http://video.animetop.info/720/1.mp4","std":"http://video.animetop.info/1.mp4","preview":"http://media.animetop.info/img/1.jpg"},
            {"name":"2 серия","hd":"http://video.animetop.info/720/2.mp4","std":"http://video.animetop.info/2.mp4","preview":null}
        ]"#;
        let voices = AnimeVostProvider::parse_playlist_json(fixture).unwrap();
        assert_eq!(voices.len(), 1);
        assert_eq!(voices[0].episodes.len(), 2);
        assert_eq!(voices[0].episodes[0].number, 1.0);
    }
}
