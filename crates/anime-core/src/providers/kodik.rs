use crate::error::{CoreError, Result};
use crate::models::{
    AnimeSummary, EpisodeInfo, ProviderConfig, StreamFormat, StreamOption, VoiceoverKind,
    VoiceoverOption,
};
use crate::providers::{normalize_scheme, resolve_base_url, AnimeProvider, ProviderSearchHit};
use async_trait::async_trait;
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use regex::Regex;
use reqwest::Client;
use serde::Deserialize;
use std::collections::HashMap;

const DEFAULT_API_BASE: &str = "https://kodik-api.com";

pub struct KodikProvider {
    http: Client,
}

#[derive(Debug, Deserialize)]
struct FtorResponse {
    links: Option<HashMap<String, Vec<FtorLink>>>,
}

#[derive(Debug, Deserialize)]
struct FtorLink {
    src: String,
    #[serde(rename = "type")]
    mime: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct KodikUrlParams {
    #[serde(default)]
    d: String,
    #[serde(default)]
    d_sign: String,
    #[serde(default)]
    pd: String,
    #[serde(default)]
    pd_sign: String,
    #[serde(default, rename = "ref")]
    r_ref: String,
    #[serde(default)]
    ref_sign: String,
}

#[derive(Debug, PartialEq, Eq)]
struct KodikEmbedParams {
    d: String,
    d_sign: String,
    pd: String,
    pd_sign: String,
    r_ref: String,
    ref_sign: String,
    v_type: String,
    v_hash: String,
    v_id: String,
}

#[derive(Debug, Deserialize)]
struct KodikApiListResp {
    #[serde(default)]
    results: Vec<KodikApiItem>,
}

#[derive(Debug, Deserialize)]
struct KodikApiItem {
    id: String,
    title: String,
    title_orig: Option<String>,
    shikimori_id: Option<String>,
    year: Option<i32>,
    link: String,
    episodes_count: Option<i32>,
    translation: Option<KodikTranslation>,
    #[serde(default)]
    seasons: HashMap<String, KodikSeason>,
}

#[derive(Debug, Deserialize)]
struct KodikTranslation {
    id: i64,
    title: String,
    #[serde(rename = "type")]
    kind: Option<String>,
}

#[derive(Debug, Deserialize)]
struct KodikSeason {
    #[serde(default)]
    episodes: HashMap<String, String>,
}

impl KodikProvider {
    pub fn new(http: Client) -> Self {
        Self { http }
    }

    /// Decode Kodik's Caesar-shifted Base64 stream URL by testing all 26 shifts.
    pub fn decode_kodik_url(encoded: &str) -> Option<String> {
        if encoded.starts_with("http://") || encoded.starts_with("https://") || encoded.starts_with("//") {
            return Some(normalize_scheme(encoded));
        }

        for shift in 0u8..26 {
            let shifted: String = encoded
                .chars()
                .map(|ch| match ch {
                    'A'..='Z' => ((((ch as u8 - b'A') + shift) % 26) + b'A') as char,
                    'a'..='z' => ((((ch as u8 - b'a') + shift) % 26) + b'a') as char,
                    _ => ch,
                })
                .collect();

            let mut padded = shifted;
            while !padded.len().is_multiple_of(4) {
                padded.push('=');
            }

            if let Ok(bytes) = B64.decode(padded.as_bytes()) {
                if let Ok(decoded) = String::from_utf8(bytes) {
                    if decoded.starts_with("http://")
                        || decoded.starts_with("https://")
                        || decoded.starts_with("//")
                    {
                        return Some(normalize_scheme(&decoded));
                    }
                }
            }
        }
        None
    }

    /// Parse signature & video params from either classic `vInfo` or modern `urlParams` Kodik embed HTML.
    fn parse_embed_params(html: &str, full_url: &str, host: &str) -> Result<KodikEmbedParams> {
        let url_params: KodikUrlParams = capture_re(html, r#"var\s+urlParams\s*=\s*'([^']+)'"#)
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();

        let d = capture_re(html, r#"var\s+domain\s*=\s*"([^"]+)";"#)
            .filter(|s| !s.is_empty())
            .unwrap_or(url_params.d);
        let d_sign = capture_re(html, r#"var\s+d_sign\s*=\s*"([^"]+)";"#)
            .filter(|s| !s.is_empty())
            .unwrap_or(url_params.d_sign);
        let pd = capture_re(html, r#"var\s+pd\s*=\s*"([^"]+)";"#)
            .filter(|s| !s.is_empty())
            .or_else(|| (!url_params.pd.is_empty()).then_some(url_params.pd))
            .unwrap_or_else(|| host.to_string());
        let pd_sign = capture_re(html, r#"var\s+pd_sign\s*=\s*"([^"]+)";"#)
            .filter(|s| !s.is_empty())
            .unwrap_or(url_params.pd_sign);
        let raw_ref = capture_re(html, r#"var\s+ref\s*=\s*"([^"]+)";"#)
            .filter(|s| !s.is_empty())
            .unwrap_or(url_params.r_ref);
        let r_ref = urlencoding::decode(&raw_ref)
            .map(|c| c.into_owned())
            .unwrap_or(raw_ref);
        let ref_sign = capture_re(html, r#"var\s+ref_sign\s*=\s*"([^"]+)";"#)
            .filter(|s| !s.is_empty())
            .unwrap_or(url_params.ref_sign);

        let v_type = capture_re(html, r#"vInfo\.type\s*=\s*'([^']+)'"#)
            .or_else(|| capture_re(html, r#"var\s+type\s*=\s*"([^"]+)";"#))
            .ok_or_else(|| CoreError::Provider {
                provider: "kodik".into(),
                message: "Could not find vInfo.type in Kodik embed".into(),
            })?;
        let v_hash = capture_re(html, r#"vInfo\.hash\s*=\s*'([^']+)'"#)
            .or_else(|| capture_re(html, r#"/(?:video|seria|season)/\d+/([0-9a-fA-F]{16,64})"#))
            .or_else(|| capture_re(full_url, r#"/(?:video|seria|season)/\d+/([0-9a-fA-F]{16,64})"#))
            .ok_or_else(|| CoreError::Provider {
                provider: "kodik".into(),
                message: "Could not find vInfo.hash in Kodik embed".into(),
            })?;
        let v_id = capture_re(html, r#"vInfo\.id\s*=\s*'([^']+)'"#)
            .or_else(|| capture_re(html, r#"var\s+videoId\s*=\s*"([^"]+)";"#))
            .ok_or_else(|| CoreError::Provider {
                provider: "kodik".into(),
                message: "Could not find vInfo.id in Kodik embed".into(),
            })?;

        Ok(KodikEmbedParams {
            d,
            d_sign,
            pd,
            pd_sign,
            r_ref,
            ref_sign,
            v_type,
            v_hash,
            v_id,
        })
    }

    /// Fetch a Kodik embed page, extract `vInfo` + signature variables, call `/ftor`,
    /// and decode direct `.m3u8` / `.mp4` streams for all available qualities.
    pub async fn extract_embed_streams(
        http: &Client,
        embed_url: &str,
        referer: &str,
    ) -> Result<Vec<StreamOption>> {
        let full_url = normalize_scheme(embed_url);
        let html = http
            .get(&full_url)
            .header("Referer", referer)
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?;

        let host = extract_host(&full_url).unwrap_or_else(|| "kodikplayer.com".to_string());
        let p = Self::parse_embed_params(&html, &full_url, &host)?;

        let ftor_url = format!("https://{}/ftor", host);
        let resp: FtorResponse = http
            .post(&ftor_url)
            .header("X-Requested-With", "XMLHttpRequest")
            .header("Referer", &full_url)
            .form(&[
                ("d", p.d.as_str()),
                ("d_sign", p.d_sign.as_str()),
                ("pd", p.pd.as_str()),
                ("pd_sign", p.pd_sign.as_str()),
                ("ref", p.r_ref.as_str()),
                ("ref_sign", p.ref_sign.as_str()),
                ("bad_user", "false"),
                ("cdn_is_working", "true"),
                ("type", p.v_type.as_str()),
                ("hash", p.v_hash.as_str()),
                ("id", p.v_id.as_str()),
            ])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        let links = resp.links.unwrap_or_default();
        let mut out = Vec::new();
        for (q_key, items) in links {
            let height = q_key.trim_end_matches('p').parse::<u32>().unwrap_or(720);
            let quality = format!("{}p", height);
            for item in items {
                if let Some(decoded_url) = Self::decode_kodik_url(&item.src) {
                    let format = if item
                        .mime
                        .as_deref()
                        .map(|m| m.contains("mpegURL"))
                        .unwrap_or(false)
                        || decoded_url.contains(".m3u8")
                    {
                        StreamFormat::Hls
                    } else {
                        StreamFormat::Mp4
                    };
                    let mut headers = HashMap::new();
                    headers.insert("Referer".to_string(), format!("https://{}/", host));
                    out.push(StreamOption {
                        quality: quality.clone(),
                        height,
                        url: decoded_url,
                        format,
                        headers,
                        subtitles_url: None,
                    });
                }
            }
        }
        out.sort_by_key(|a| std::cmp::Reverse(a.height));
        Ok(out)
    }
}

#[async_trait]
impl AnimeProvider for KodikProvider {
    fn id(&self) -> &'static str {
        "kodik"
    }

    fn display_name(&self) -> &'static str {
        "Kodik API"
    }

    async fn search(&self, query: &str, cfg: &ProviderConfig) -> Result<Vec<ProviderSearchHit>> {
        let Some(token) = cfg.api_token.as_deref().filter(|t| !t.trim().is_empty()) else {
            return Ok(vec![]);
        };
        let url = format!(
            "{}/search?token={}&title={}&types=anime-serial,anime&with_episodes=true",
            resolve_base_url(cfg, DEFAULT_API_BASE),
            urlencoding::encode(token.trim()),
            urlencoding::encode(query.trim())
        );
        let resp: KodikApiListResp = self
            .http
            .get(&url)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        let mut seen = std::collections::HashSet::new();
        let mut hits = Vec::new();
        for item in resp.results {
            let shiki_id = item.shikimori_id.as_deref().and_then(|s| s.parse::<i64>().ok());
            let key = shiki_id
                .map(|id| format!("shiki:{}", id))
                .unwrap_or_else(|| item.title.clone());
            if !seen.insert(key) {
                continue;
            }
            hits.push(ProviderSearchHit {
                provider_id: self.id().to_string(),
                provider_name: self.display_name().to_string(),
                provider_anime_id: shiki_id
                    .map(|s| format!("shiki:{}", s))
                    .unwrap_or_else(|| format!("title:{}", item.title)),
                shikimori_id: shiki_id,
                title: item.title,
                title_en: item.title_orig,
                poster_url: None,
                year: item.year,
                episodes_total: item.episodes_count,
            });
        }
        Ok(hits)
    }

    async fn latest(
        &self,
        page: u32,
        limit: u32,
        cfg: &ProviderConfig,
    ) -> Result<Vec<AnimeSummary>> {
        if page > 1 {
            return Ok(vec![]);
        }
        let Some(token) = cfg.api_token.as_deref().filter(|t| !t.trim().is_empty()) else {
            return Ok(vec![]);
        };
        let url = format!(
            "{}/list?token={}&limit={}&types=anime-serial,anime",
            resolve_base_url(cfg, DEFAULT_API_BASE),
            urlencoding::encode(token.trim()),
            limit.clamp(1, 50)
        );
        let resp: KodikApiListResp = self
            .http
            .get(&url)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        Ok(resp
            .results
            .into_iter()
            .map(|item| {
                let shiki_id = item.shikimori_id.as_deref().and_then(|s| s.parse::<i64>().ok());
                let provider_anime_id = shiki_id
                    .map(|s| format!("shiki:{}", s))
                    .unwrap_or_else(|| format!("title:{}", item.title));
                AnimeSummary {
                    anime_key: shiki_id
                        .map(|id| format!("shiki:{}", id))
                        .unwrap_or_else(|| format!("kodik:{}", item.id)),
                    shikimori_id: shiki_id,
                    mal_id: None,
                    title_ru: item.title,
                    title_en: item.title_orig,
                    kind: None,
                    status: None,
                    year: item.year,
                    episodes_total: item.episodes_count,
                    score: None,
                    poster_url: None,
                    genres: vec![],
                    source_hint: Some(format!("kodik:{}", provider_anime_id)),
                }
            })
            .collect())
    }

    async fn get_voiceovers(
        &self,
        provider_anime_id: &str,
        cfg: &ProviderConfig,
    ) -> Result<Vec<VoiceoverOption>> {
        let Some(token) = cfg.api_token.as_deref().filter(|t| !t.trim().is_empty()) else {
            return Ok(vec![]);
        };
        let query_param = if let Some(shiki) = provider_anime_id.strip_prefix("shiki:") {
            format!("shikimori_id={}", urlencoding::encode(shiki))
        } else {
            let title = provider_anime_id.strip_prefix("title:").unwrap_or(provider_anime_id);
            format!("title={}", urlencoding::encode(title))
        };
        let url = format!(
            "{}/search?token={}&{}&with_episodes=true",
            resolve_base_url(cfg, DEFAULT_API_BASE),
            urlencoding::encode(token.trim()),
            query_param
        );
        let resp: KodikApiListResp = self
            .http
            .get(&url)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        let mut voiceovers = Vec::new();
        for item in resp.results {
            let tr = item.translation.unwrap_or(KodikTranslation {
                id: 0,
                title: "Kodik".to_string(),
                kind: Some("voice".to_string()),
            });
            let kind = if tr.kind.as_deref() == Some("subtitles") {
                VoiceoverKind::Sub
            } else {
                VoiceoverKind::Dub
            };

            let mut episodes = Vec::new();
            for (_season, season_data) in item.seasons {
                for (ep_num_str, ep_link) in season_data.episodes {
                    if let Ok(num) = ep_num_str.parse::<f64>() {
                        episodes.push(EpisodeInfo {
                            number: num,
                            title: Some(format!("Серия {}", ep_num_str)),
                            episode_ref: ep_link,
                            preview_url: None,
                            duration_sec: None,
                            opening: None,
                            ending: None,
                        });
                    }
                }
            }
            if episodes.is_empty() {
                episodes.push(EpisodeInfo {
                    number: 1.0,
                    title: Some("Фильм / Серия 1".to_string()),
                    episode_ref: item.link,
                    preview_url: None,
                    duration_sec: None,
                    opening: None,
                    ending: None,
                });
            }
            episodes.sort_by(|a, b| a.number.total_cmp(&b.number));
            voiceovers.push(VoiceoverOption {
                id: tr.id.to_string(),
                name: tr.title,
                kind,
                episodes,
            });
        }
        Ok(voiceovers)
    }

    async fn get_streams(
        &self,
        episode_ref: &str,
        _cfg: &ProviderConfig,
    ) -> Result<Vec<StreamOption>> {
        Self::extract_embed_streams(&self.http, episode_ref, "https://kodik.info/").await
    }
}

fn extract_host(url: &str) -> Option<String> {
    let without_scheme = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    Some(without_scheme.split('/').next()?.to_string())
}

fn capture_re(haystack: &str, pattern: &str) -> Option<String> {
    let re = Regex::new(pattern).ok()?;
    re.captures(haystack)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_kodik_caesar_base64_url() {
        // Real observed shift-18 payload structure for "https://example.com/720.m3u8"
        let original = "https://example.com/720.m3u8";
        let b64 = B64.encode(original.as_bytes());
        // Apply inverse shift (8) so shift 18 restores it
        let encoded: String = b64
            .chars()
            .map(|ch| match ch {
                'A'..='Z' => ((((ch as u8 - b'A') + 8) % 26) + b'A') as char,
                'a'..='z' => ((((ch as u8 - b'a') + 8) % 26) + b'a') as char,
                _ => ch,
            })
            .collect();
        let decoded = KodikProvider::decode_kodik_url(&encoded).unwrap();
        assert_eq!(decoded, original);
    }

    #[test]
    fn parses_kodikplayer_url_params_embed() {
        let html = r#"
            <script type="text/javascript">
              var type = "seria";
              var videoId = "1211977";
              var urlParams = '{"d":"yummyani.me","d_sign":"sig1","pd":"kodikplayer.com","pd_sign":"sig2","ref":"https%3A%2F%2Fyummyani.me%2F","ref_sign":"sig3"}';
            </script>
        "#;
        let url = "https://kodikplayer.com/season/94795/d5a209e95d68094e346175d7357ef0c7/720p";
        let params = KodikProvider::parse_embed_params(html, url, "kodikplayer.com").unwrap();
        assert_eq!(params.d, "yummyani.me");
        assert_eq!(params.r_ref, "https://yummyani.me/");
        assert_eq!(params.v_type, "seria");
        assert_eq!(params.v_hash, "d5a209e95d68094e346175d7357ef0c7");
        assert_eq!(params.v_id, "1211977");
    }
}
