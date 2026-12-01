use crate::error::{CoreError, Result};
use crate::models::{
    AnimeSummary, EpisodeInfo, ProviderConfig, StreamOption, VoiceoverKind, VoiceoverOption,
};
use crate::providers::kodik::KodikProvider;
use crate::providers::{normalize_scheme, resolve_base_url, AnimeProvider, ProviderSearchHit};
use async_trait::async_trait;
use regex::Regex;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::OnceLock;

const DEFAULT_BASE: &str = "https://api.lib.social/api";
const ANIMELIB_REFERER: &str = "https://anilib.me/";

pub struct AnimeLibProvider {
    http: Client,
}

#[derive(Debug, Deserialize)]
struct AlAnimeListResp {
    #[serde(default)]
    data: Vec<AlAnime>,
}

#[derive(Debug, Deserialize)]
struct AlAnime {
    id: i64,
    name: String,
    rus_name: Option<String>,
    eng_name: Option<String>,
    cover: Option<AlCover>,
    rating: Option<AlRating>,
    #[serde(rename = "releaseDateString")]
    release_date_string: Option<String>,
    #[serde(rename = "type")]
    kind: Option<AlLabel>,
    status: Option<AlLabel>,
    shikimori_href: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AlCover {
    default: Option<String>,
    md: Option<String>,
    thumbnail: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AlRating {
    average: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AlLabel {
    label: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AlEpisodesResp {
    #[serde(default)]
    data: Vec<AlEpisode>,
}

#[derive(Debug, Deserialize)]
struct AlEpisode {
    id: i64,
    name: Option<String>,
    number: String,
    #[serde(rename = "episodeType")]
    episode_type: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AlEpisodeDetailResp {
    data: AlEpisodeDetail,
}

#[derive(Debug, Deserialize)]
struct AlEpisodeDetail {
    #[serde(default)]
    players: Vec<AlPlayerEntry>,
}

#[derive(Debug, Deserialize)]
struct AlPlayerEntry {
    player: Option<String>,
    translation_type: Option<AlLabel>,
    team: Option<AlTeam>,
    src: Option<String>,
    views: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct AlTeam {
    id: i64,
    name: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct AlEpisodeRef {
    ep_id: i64,
    team_id: i64,
    direct_src: Option<String>,
}

impl AnimeLibProvider {
    pub fn new(http: Client) -> Self {
        Self { http }
    }

    fn extract_shiki_id(href: Option<&str>) -> Option<i64> {
        static RE: OnceLock<Regex> = OnceLock::new();
        let s = href?;
        let re = RE.get_or_init(|| Regex::new(r"/animes?/(\d+)").expect("valid regex"));
        re.captures(s)
            .and_then(|c| c.get(1))
            .and_then(|m| m.as_str().parse::<i64>().ok())
    }

    fn extract_year(date_str: Option<&str>) -> Option<i32> {
        static RE: OnceLock<Regex> = OnceLock::new();
        let s = date_str?;
        let re = RE.get_or_init(|| Regex::new(r"(19\d{2}|20\d{2})").expect("valid regex"));
        re.captures(s)
            .and_then(|c| c.get(1))
            .and_then(|m| m.as_str().parse::<i32>().ok())
    }

    fn pick_poster(cover: Option<&AlCover>) -> Option<String> {
        let c = cover?;
        c.default
            .as_deref()
            .or(c.md.as_deref())
            .or(c.thumbnail.as_deref())
            .filter(|u| !u.trim().is_empty())
            .map(normalize_scheme)
    }

    pub fn build_voiceovers_from_fixtures(
        episodes_json: &str,
        first_ep_detail_json: &str,
    ) -> Result<Vec<VoiceoverOption>> {
        let ep_resp: AlEpisodesResp = serde_json::from_str(episodes_json)?;
        let detail_resp: AlEpisodeDetailResp = serde_json::from_str(first_ep_detail_json)?;

        let mut eps: Vec<AlEpisode> = ep_resp
            .data
            .into_iter()
            .filter(|e| e.episode_type.as_deref() != Some("preview"))
            .collect();
        if eps.is_empty() {
            return Ok(vec![]);
        }
        eps.sort_by(|a, b| {
            let na = a.number.trim().parse::<f64>().unwrap_or(0.0);
            let nb = b.number.trim().parse::<f64>().unwrap_or(0.0);
            na.total_cmp(&nb)
        });

        let first_ep_id = eps[0].id;
        let mut teams: BTreeMap<i64, (String, VoiceoverKind, i64, String)> = BTreeMap::new();
        for p in detail_resp.data.players {
            let Some(src) = p.src.filter(|s| !s.trim().is_empty()) else {
                continue;
            };
            let is_kodik = p.player.as_deref() == Some("Kodik") || src.contains("kodik");
            if !is_kodik {
                continue;
            }
            let Some(team) = p.team else {
                continue;
            };
            let kind_label = p
                .translation_type
                .and_then(|t| t.label)
                .unwrap_or_default()
                .to_lowercase();
            let kind = if kind_label.contains("субтитр") || kind_label.contains("sub") {
                VoiceoverKind::Sub
            } else {
                VoiceoverKind::Dub
            };
            let views = p.views.unwrap_or(0);
            match teams.get(&team.id) {
                Some((_, _, prev_v, _)) if *prev_v >= views => {}
                _ => {
                    teams.insert(team.id, (team.name, kind, views, normalize_scheme(&src)));
                }
            }
        }

        let mut ranked: Vec<(i64, VoiceoverOption)> = Vec::with_capacity(teams.len());
        for (team_id, (team_name, kind, views, first_src)) in teams {
            let mut ep_list = Vec::with_capacity(eps.len());
            for ep in &eps {
                let num = ep.number.trim().parse::<f64>().unwrap_or(1.0);
                let ref_json = serde_json::to_string(&AlEpisodeRef {
                    ep_id: ep.id,
                    team_id,
                    direct_src: if ep.id == first_ep_id {
                        Some(first_src.clone())
                    } else {
                        None
                    },
                })?;
                ep_list.push(EpisodeInfo {
                    number: num,
                    title: ep.name.clone().filter(|s| !s.trim().is_empty()),
                    episode_ref: ref_json,
                    preview_url: None,
                    duration_sec: None,
                    opening: None,
                    ending: None,
                });
            }
            ranked.push((
                views,
                VoiceoverOption {
                    id: team_id.to_string(),
                    name: team_name,
                    kind,
                    episodes: ep_list,
                },
            ));
        }
        ranked.sort_by_key(|r| std::cmp::Reverse(r.0));
        Ok(ranked.into_iter().map(|(_, vo)| vo).collect())
    }
}

#[async_trait]
impl AnimeProvider for AnimeLibProvider {
    fn id(&self) -> &'static str {
        "animelib"
    }

    fn display_name(&self) -> &'static str {
        "AnimeLib"
    }

    async fn search(&self, query: &str, cfg: &ProviderConfig) -> Result<Vec<ProviderSearchHit>> {
        let url = format!(
            "{}/anime?q={}",
            resolve_base_url(cfg, DEFAULT_BASE),
            urlencoding::encode(query.trim())
        );
        let resp: AlAnimeListResp = self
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
                let title = a
                    .rus_name
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| a.name.clone());
                let title_en = a.eng_name.filter(|s| !s.trim().is_empty()).or(Some(a.name));
                let year = Self::extract_year(a.release_date_string.as_deref());
                let poster_url = Self::pick_poster(a.cover.as_ref());
                let shikimori_id = Self::extract_shiki_id(a.shikimori_href.as_deref());
                ProviderSearchHit {
                    provider_id: self.id().to_string(),
                    provider_name: self.display_name().to_string(),
                    provider_anime_id: a.id.to_string(),
                    shikimori_id,
                    title,
                    title_en,
                    poster_url,
                    year,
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
            "{}/anime?sort_by=last_episode_at&fields[]=rate&fields[]=releaseDate&page={}",
            resolve_base_url(cfg, DEFAULT_BASE),
            page.max(1)
        );
        let resp: AlAnimeListResp = self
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
            .take(limit.clamp(1, 30) as usize)
            .map(|a| {
                let shiki_id = Self::extract_shiki_id(a.shikimori_href.as_deref());
                let title_ru = a
                    .rus_name
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| a.name.clone());
                let title_en = a.eng_name.filter(|s| !s.trim().is_empty()).or(Some(a.name));
                let score = a
                    .rating
                    .and_then(|r| r.average)
                    .and_then(|s| s.parse::<f64>().ok());
                let anime_key = shiki_id
                    .map(|id| format!("shiki:{}", id))
                    .unwrap_or_else(|| format!("animelib:{}", a.id));

                AnimeSummary {
                    anime_key,
                    shikimori_id: shiki_id,
                    mal_id: None,
                    title_ru,
                    title_en,
                    kind: a.kind.and_then(|k| k.label),
                    status: a.status.and_then(|s| s.label),
                    year: Self::extract_year(a.release_date_string.as_deref()),
                    episodes_total: None,
                    score,
                    poster_url: Self::pick_poster(a.cover.as_ref()),
                    genres: vec![],
                    source_hint: Some(format!("animelib:{}", a.id)),
                }
            })
            .collect())
    }

    async fn get_voiceovers(
        &self,
        provider_anime_id: &str,
        cfg: &ProviderConfig,
    ) -> Result<Vec<VoiceoverOption>> {
        let base = resolve_base_url(cfg, DEFAULT_BASE);
        let ep_url = format!(
            "{}/episodes?anime_id={}",
            base,
            urlencoding::encode(provider_anime_id)
        );
        let ep_json = self
            .http
            .get(&ep_url)
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?;
        let ep_resp: AlEpisodesResp = serde_json::from_str(&ep_json)?;

        let first_ep = ep_resp
            .data
            .iter()
            .find(|e| e.episode_type.as_deref() != Some("preview"))
            .ok_or_else(|| CoreError::Provider {
                provider: "animelib".into(),
                message: "No episodes found on AnimeLib".into(),
            })?;

        let detail_url = format!("{}/episodes/{}", base, first_ep.id);
        let detail_json = self
            .http
            .get(&detail_url)
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?;

        Self::build_voiceovers_from_fixtures(&ep_json, &detail_json)
    }

    async fn get_streams(
        &self,
        episode_ref: &str,
        cfg: &ProviderConfig,
    ) -> Result<Vec<StreamOption>> {
        let ref_obj: AlEpisodeRef =
            serde_json::from_str(episode_ref).map_err(|e| CoreError::Provider {
                provider: "animelib".into(),
                message: format!("Invalid episode_ref: {}", e),
            })?;

        let src = if let Some(u) = ref_obj.direct_src {
            u
        } else {
            let url = format!("{}/episodes/{}", resolve_base_url(cfg, DEFAULT_BASE), ref_obj.ep_id);
            let detail: AlEpisodeDetailResp = self
                .http
                .get(&url)
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            detail
                .data
                .players
                .into_iter()
                .find(|p| {
                    p.team.as_ref().map(|t| t.id) == Some(ref_obj.team_id)
                        && p.src.as_deref().map(|s| s.contains("kodik")).unwrap_or(false)
                })
                .and_then(|p| p.src)
                .map(|s| normalize_scheme(&s))
                .ok_or_else(|| CoreError::Provider {
                    provider: "animelib".into(),
                    message: "No Kodik stream found for selected voiceover on this episode".into(),
                })?
        };

        KodikProvider::extract_embed_streams(&self.http, &src, ANIMELIB_REFERER).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_animelib_episodes_and_players() {
        let eps = r#"{
            "data": [
                {"id": 10, "name": "Трейлер", "number": "1", "episodeType": "preview"},
                {"id": 11, "name": "Первая серия", "number": "1", "episodeType": "tv"},
                {"id": 12, "name": "Вторая серия", "number": "2", "episodeType": "tv"}
            ]
        }"#;
        let ep1 = r#"{
            "data": {
                "players": [
                    {
                        "player": "Kodik",
                        "translation_type": {"label": "Озвучка"},
                        "team": {"id": 32412, "name": "AniLibria.TV"},
                        "src": "//kodikplayer.com/seria/1211977/abc/720p",
                        "views": 300
                    },
                    {
                        "player": "Kodik",
                        "translation_type": {"label": "Субтитры"},
                        "team": {"id": 999, "name": "Crunchyroll"},
                        "src": "//kodikplayer.com/seria/1211978/def/720p",
                        "views": 120
                    }
                ]
            }
        }"#;
        let voices = AnimeLibProvider::build_voiceovers_from_fixtures(eps, ep1).unwrap();
        assert_eq!(voices.len(), 2);
        assert_eq!(voices[0].name, "AniLibria.TV");
        assert_eq!(voices[0].kind, VoiceoverKind::Dub);
        assert_eq!(voices[0].episodes.len(), 2);
        assert_eq!(voices[1].kind, VoiceoverKind::Sub);
    }
}
