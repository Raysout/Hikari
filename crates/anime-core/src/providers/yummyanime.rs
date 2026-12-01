use crate::error::{CoreError, Result};
use crate::models::{
    AnimeSummary, EpisodeInfo, ProviderConfig, SkipSegment, StreamOption, VoiceoverKind,
    VoiceoverOption,
};
use crate::providers::kodik::KodikProvider;
use crate::providers::{normalize_scheme, resolve_base_url, AnimeProvider, ProviderSearchHit};
use async_trait::async_trait;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const DEFAULT_BASE: &str = "https://api.yani.tv";
const YUMMY_REFERER: &str = "https://yummyani.me/";

pub struct YummyAnimeProvider {
    http: Client,
}

#[derive(Debug, Deserialize)]
struct YaniListResp {
    #[serde(default)]
    response: Vec<YaniAnime>,
}

#[derive(Debug, Deserialize)]
struct YaniVideosResp {
    #[serde(default)]
    response: Vec<YaniVideoItem>,
}

#[derive(Debug, Deserialize)]
struct YaniAnime {
    anime_id: i64,
    title: String,
    #[serde(default)]
    other_titles: Vec<String>,
    year: Option<i32>,
    poster: Option<YaniPoster>,
    rating: Option<YaniRating>,
    #[serde(default)]
    genres: Vec<YaniGenre>,
    anime_status: Option<YaniStatus>,
    #[serde(rename = "type")]
    kind: Option<YaniType>,
    episodes: Option<YaniEpisodesCount>,
    remote_ids: Option<YaniRemoteIds>,
}

#[derive(Debug, Deserialize)]
struct YaniPoster {
    fullsize: Option<String>,
    big: Option<String>,
    medium: Option<String>,
}

#[derive(Debug, Deserialize)]
struct YaniRating {
    average: Option<f64>,
    shikimori_rating: Option<f64>,
}

#[derive(Debug, Deserialize)]
struct YaniGenre {
    title: String,
}

#[derive(Debug, Deserialize)]
struct YaniStatus {
    alias: Option<String>,
}

#[derive(Debug, Deserialize)]
struct YaniType {
    shortname: Option<String>,
    name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct YaniEpisodesCount {
    count: Option<i32>,
    aired: Option<i32>,
}

#[derive(Debug, Deserialize)]
struct YaniRemoteIds {
    shikimori_id: Option<i64>,
    myanimelist_id: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct YaniVideoItem {
    data: Option<YaniVideoData>,
    number: Option<String>,
    iframe_url: Option<String>,
    skips: Option<YaniSkips>,
    views: Option<i64>,
    duration: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct YaniVideoData {
    player: Option<String>,
    dubbing: Option<String>,
}

#[derive(Debug, Deserialize)]
struct YaniSkips {
    opening: Option<YaniSkipSpan>,
    ending: Option<YaniSkipSpan>,
}

#[derive(Debug, Deserialize)]
struct YaniSkipSpan {
    time: Option<i64>,
    length: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize)]
struct YaniEpisodeRef {
    iframe_url: String,
    referer: String,
}

impl YummyAnimeProvider {
    pub fn new(http: Client) -> Self {
        Self { http }
    }

    fn abs_poster(poster: Option<&YaniPoster>) -> Option<String> {
        let p = poster?;
        let raw = p
            .fullsize
            .as_deref()
            .or(p.big.as_deref())
            .or(p.medium.as_deref())?;
        if raw.trim().is_empty() {
            None
        } else {
            Some(normalize_scheme(raw))
        }
    }

    fn pick_title_en(other_titles: &[String]) -> Option<String> {
        other_titles
            .iter()
            .find(|t| t.is_ascii() && !t.trim().is_empty())
            .cloned()
    }

    fn is_announcement(a: &YaniAnime) -> bool {
        a.anime_status
            .as_ref()
            .and_then(|s| s.alias.as_deref())
            == Some("announcement")
    }

    fn map_skip(span: Option<YaniSkipSpan>) -> Option<SkipSegment> {
        let s = span?;
        let start = s.time?;
        let len = s.length?;
        if len > 0 {
            Some(SkipSegment {
                start,
                stop: start + len,
            })
        } else {
            None
        }
    }

    pub fn parse_videos_json(json: &str) -> Result<Vec<VoiceoverOption>> {
        type DubBucket = (i64, BTreeMap<String, (i64, EpisodeInfo)>);
        let resp: YaniVideosResp = serde_json::from_str(json)?;
        let mut by_dub: BTreeMap<String, DubBucket> = BTreeMap::new();

        for v in resp.response {
            let Some(iframe) = v.iframe_url.filter(|u| !u.trim().is_empty()) else {
                continue;
            };
            let player_name = v
                .data
                .as_ref()
                .and_then(|d| d.player.as_deref())
                .unwrap_or_default()
                .to_lowercase();
            let is_kodik = player_name.contains("kodik") || iframe.contains("kodik");
            if !is_kodik {
                continue;
            }

            let dub_name = v
                .data
                .as_ref()
                .and_then(|d| d.dubbing.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("YummyAnime")
                .to_string();

            let num_str = v.number.as_deref().unwrap_or("1").trim();
            let num = num_str.parse::<f64>().unwrap_or(1.0);
            let views = v.views.unwrap_or(0);

            let ref_json = serde_json::to_string(&YaniEpisodeRef {
                iframe_url: normalize_scheme(&iframe),
                referer: YUMMY_REFERER.to_string(),
            })?;

            let ep = EpisodeInfo {
                number: num,
                title: None,
                episode_ref: ref_json,
                preview_url: None,
                duration_sec: v.duration,
                opening: Self::map_skip(v.skips.as_ref().and_then(|s| s.opening.as_ref()).map(|o| {
                    YaniSkipSpan {
                        time: o.time,
                        length: o.length,
                    }
                })),
                ending: Self::map_skip(v.skips.as_ref().and_then(|s| s.ending.as_ref()).map(|e| {
                    YaniSkipSpan {
                        time: e.time,
                        length: e.length,
                    }
                })),
            };

            let dub_entry = by_dub
                .entry(dub_name)
                .or_insert_with(|| (0, BTreeMap::new()));
            dub_entry.0 += views;
            let num_key = format!("{:.2}", num);
            match dub_entry.1.get(&num_key) {
                Some((prev_views, _)) if *prev_views >= views => {}
                _ => {
                    dub_entry.1.insert(num_key, (views, ep));
                }
            }
        }

        let mut ranked: Vec<(i64, VoiceoverOption)> = Vec::with_capacity(by_dub.len());
        for (dub_name, (total_views, ep_map)) in by_dub {
            let lower = dub_name.to_lowercase();
            let kind = if lower.contains("субтитр") || lower.contains("sub") || lower.contains("саб")
            {
                VoiceoverKind::Sub
            } else {
                VoiceoverKind::Dub
            };
            let mut episodes: Vec<EpisodeInfo> =
                ep_map.into_values().map(|(_, ep)| ep).collect();
            episodes.sort_by(|a, b| a.number.total_cmp(&b.number));
            if episodes.is_empty() {
                continue;
            }
            ranked.push((
                total_views,
                VoiceoverOption {
                    id: dub_name.clone(),
                    name: dub_name,
                    kind,
                    episodes,
                },
            ));
        }

        ranked.sort_by_key(|r| std::cmp::Reverse(r.0));
        Ok(ranked.into_iter().map(|(_, vo)| vo).collect())
    }
}

#[async_trait]
impl AnimeProvider for YummyAnimeProvider {
    fn id(&self) -> &'static str {
        "yummyanime"
    }

    fn display_name(&self) -> &'static str {
        "YummyAnime"
    }

    async fn search(&self, query: &str, cfg: &ProviderConfig) -> Result<Vec<ProviderSearchHit>> {
        let url = format!(
            "{}/anime?q={}&limit=15",
            resolve_base_url(cfg, DEFAULT_BASE),
            urlencoding::encode(query.trim())
        );
        let mut req = self.http.get(&url).header("Lang", "ru");
        if let Some(tok) = cfg.api_token.as_deref().filter(|t| !t.is_empty()) {
            req = req.header("X-Application", tok);
        }
        let resp: YaniListResp = req.send().await?.error_for_status()?.json().await?;

        Ok(resp
            .response
            .into_iter()
            .filter(|a| !Self::is_announcement(a))
            .map(|a| ProviderSearchHit {
                provider_id: self.id().to_string(),
                provider_name: self.display_name().to_string(),
                provider_anime_id: a.anime_id.to_string(),
                shikimori_id: a.remote_ids.as_ref().and_then(|r| r.shikimori_id).filter(|&id| id > 0),
                title: a.title,
                title_en: Self::pick_title_en(&a.other_titles),
                poster_url: Self::abs_poster(a.poster.as_ref()),
                year: a.year,
                episodes_total: a.episodes.and_then(|e| e.count.or(e.aired)),
            })
            .collect())
    }

    async fn latest(
        &self,
        page: u32,
        limit: u32,
        cfg: &ProviderConfig,
    ) -> Result<Vec<AnimeSummary>> {
        let lim = limit.clamp(1, 25);
        let offset = (page.max(1) - 1) * lim;
        let url = format!(
            "{}/anime?sort=top&status=ongoing&limit={}&offset={}",
            resolve_base_url(cfg, DEFAULT_BASE),
            lim,
            offset
        );
        let mut req = self.http.get(&url).header("Lang", "ru");
        if let Some(tok) = cfg.api_token.as_deref().filter(|t| !t.is_empty()) {
            req = req.header("X-Application", tok);
        }
        let resp: YaniListResp = req.send().await?.error_for_status()?.json().await?;

        Ok(resp
            .response
            .into_iter()
            .filter(|a| !Self::is_announcement(a))
            .map(|a| {
                let shiki_id = a
                    .remote_ids
                    .as_ref()
                    .and_then(|r| r.shikimori_id)
                    .filter(|&id| id > 0);
                let mal_id = a
                    .remote_ids
                    .as_ref()
                    .and_then(|r| r.myanimelist_id)
                    .filter(|&id| id > 0);
                let score = a
                    .rating
                    .as_ref()
                    .and_then(|r| {
                        r.shikimori_rating
                            .filter(|&v| v > 0.0)
                            .or_else(|| r.average.filter(|&v| v > 0.0))
                    })
                    .map(|v| (v * 100.0).round() / 100.0);
                let poster_url = Self::abs_poster(a.poster.as_ref());
                let title_en = Self::pick_title_en(&a.other_titles);
                let status = a.anime_status.and_then(|s| s.alias);
                let kind = a.kind.and_then(|k| k.shortname.or(k.name));
                let episodes_total = a.episodes.and_then(|e| e.count.or(e.aired));
                let genres = a.genres.into_iter().map(|g| g.title).collect();
                let anime_key = shiki_id
                    .map(|id| format!("shiki:{}", id))
                    .unwrap_or_else(|| format!("yummyanime:{}", a.anime_id));

                AnimeSummary {
                    anime_key,
                    shikimori_id: shiki_id,
                    mal_id,
                    title_ru: a.title,
                    title_en,
                    kind,
                    status,
                    year: a.year,
                    episodes_total,
                    score,
                    poster_url,
                    genres,
                    source_hint: Some(format!("yummyanime:{}", a.anime_id)),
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
            "{}/anime/{}/videos",
            resolve_base_url(cfg, DEFAULT_BASE),
            urlencoding::encode(provider_anime_id)
        );
        let mut req = self.http.get(&url).header("Lang", "ru");
        if let Some(tok) = cfg.api_token.as_deref().filter(|t| !t.is_empty()) {
            req = req.header("X-Application", tok);
        }
        let text = req.send().await?.error_for_status()?.text().await?;
        Self::parse_videos_json(&text)
    }

    async fn get_streams(
        &self,
        episode_ref: &str,
        _cfg: &ProviderConfig,
    ) -> Result<Vec<StreamOption>> {
        let ref_obj: YaniEpisodeRef =
            serde_json::from_str(episode_ref).map_err(|e| CoreError::Provider {
                provider: "yummyanime".into(),
                message: format!("Invalid episode_ref: {}", e),
            })?;
        KodikProvider::extract_embed_streams(&self.http, &ref_obj.iframe_url, &ref_obj.referer)
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_yummyanime_videos_and_skips() {
        let fixture = r#"{
            "response": [
                {
                    "data": {"player": "Плеер Kodik", "dubbing": "Озвучка AniLibria"},
                    "number": "1",
                    "iframe_url": "//kodikplayer.com/season/94795/abc/720p",
                    "skips": {"opening": {"time": 85, "length": 90}, "ending": {"time": 1400, "length": 85}},
                    "views": 1200,
                    "duration": 1500
                },
                {
                    "data": {"player": "Плеер Kodik", "dubbing": "Субтитры Crunchyroll"},
                    "number": "1",
                    "iframe_url": "//kodikplayer.com/season/94795/def/720p",
                    "skips": {"opening": null, "ending": null},
                    "views": 400,
                    "duration": 1500
                },
                {
                    "data": {"player": "Плеер Aksor", "dubbing": "Озвучка Aksor"},
                    "number": "1",
                    "iframe_url": "https://player.aksor.tv/video/123",
                    "views": 9999
                }
            ]
        }"#;
        let voices = YummyAnimeProvider::parse_videos_json(fixture).unwrap();
        assert_eq!(voices.len(), 2);
        assert_eq!(voices[0].name, "Озвучка AniLibria");
        assert_eq!(voices[0].kind, VoiceoverKind::Dub);
        assert_eq!(voices[0].episodes[0].opening.unwrap().stop, 175);
        assert_eq!(voices[1].name, "Субтитры Crunchyroll");
        assert_eq!(voices[1].kind, VoiceoverKind::Sub);
    }
}
