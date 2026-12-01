use crate::error::{CoreError, Result};
use crate::models::{
    AnimeSummary, EpisodeInfo, ProviderConfig, StreamOption, VoiceoverKind, VoiceoverOption,
};
use crate::providers::kodik::KodikProvider;
use crate::providers::{resolve_base_url, AnimeProvider, ProviderSearchHit};
use async_trait::async_trait;
use regex::Regex;
use reqwest::Client;
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const DEFAULT_BASE: &str = "https://animego.org";

pub struct AnimeGoProvider {
    http: Client,
}

#[derive(Debug, Deserialize)]
struct AgoPlayerResp {
    status: String,
    data: Option<AgoPlayerData>,
}

#[derive(Debug, Deserialize)]
struct AgoPlayerData {
    content: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct AgoEpisodeRef {
    ep_id: String,
    translation_id: String,
    direct_kodik_url: Option<String>,
    referer: String,
}

struct AgoParsedCard {
    anime_id: String,
    title_ru: String,
    title_en: Option<String>,
    poster_url: Option<String>,
    year: Option<i32>,
    score: Option<f64>,
    kind: Option<String>,
}

impl AnimeGoProvider {
    pub fn new(http: Client) -> Self {
        Self { http }
    }

    pub fn parse_search_html(html: &str, base: &str) -> Vec<ProviderSearchHit> {
        Self::parse_cards_html(html, base)
            .into_iter()
            .map(|c| ProviderSearchHit {
                provider_id: "animego".to_string(),
                provider_name: "AnimeGO".to_string(),
                provider_anime_id: c.anime_id,
                shikimori_id: None,
                title: c.title_ru,
                title_en: c.title_en,
                poster_url: c.poster_url,
                year: c.year,
                episodes_total: None,
            })
            .collect()
    }

    fn parse_cards_html(html: &str, base: &str) -> Vec<AgoParsedCard> {
        let doc = Html::parse_document(html);
        let card_sel = Selector::parse(".ani-grid__item, .ani-list__item").expect("valid selector");
        let title_link_sel = Selector::parse(".ani-grid__item-title a[href*='/anime/'], .ani-list__item-title a[href*='/anime/']").expect("valid selector");
        let any_link_sel = Selector::parse("a[href*='/anime/']").expect("valid selector");
        let img_sel = Selector::parse("img.image__img, img").expect("valid selector");
        let en_sel = Selector::parse(".fw-lighter.small").expect("valid selector");
        let rating_sel = Selector::parse(".rating-badge").expect("valid selector");
        let meta_sel = Selector::parse(".ani-grid__item-genres__link, .ani-list__item-genres__link").expect("valid selector");
        let id_re = Regex::new(r"/anime/[a-z0-9-]+-(\d+)$").expect("valid regex");
        let year_re = Regex::new(r"^(19\d{2}|20\d{2})$").expect("valid regex");

        let mut seen = std::collections::HashSet::new();
        let mut cards = Vec::new();

        for card in doc.select(&card_sel) {
            let link_opt = card.select(&title_link_sel).next().or_else(|| {
                card.select(&any_link_sel)
                    .find(|a| !a.text().collect::<String>().trim().is_empty())
            });
            let Some(link) = link_opt else {
                continue;
            };
            let Some(href) = link.value().attr("href") else {
                continue;
            };
            let path = href.strip_prefix(base).unwrap_or(href);
            if path.starts_with("/anime/top-")
                || path.starts_with("/anime/season/")
                || path.starts_with("/anime/status/")
                || path.starts_with("/anime/type/")
            {
                continue;
            }
            let Some(caps) = id_re.captures(path) else {
                continue;
            };
            let anime_id = caps[1].to_string();
            let title_ru = link.text().collect::<String>().trim().to_string();
            if title_ru.is_empty() || !seen.insert(anime_id.clone()) {
                continue;
            }

            let poster_url = card
                .select(&img_sel)
                .next()
                .and_then(|img| {
                    img.value()
                        .attr("data-original")
                        .or_else(|| img.value().attr("data-src"))
                        .or_else(|| img.value().attr("src"))
                })
                .map(str::trim)
                .filter(|u| !u.is_empty() && !u.starts_with("data:"))
                .map(|u| {
                    if u.starts_with("//") {
                        format!("https:{}", u)
                    } else if u.starts_with('/') {
                        format!("{}{}", base, u)
                    } else {
                        u.to_string()
                    }
                });

            let title_en = card
                .select(&en_sel)
                .next()
                .map(|el| el.text().collect::<String>().trim().to_string())
                .filter(|s| !s.is_empty());

            let score = card
                .select(&rating_sel)
                .next()
                .and_then(|el| {
                    el.text()
                        .collect::<String>()
                        .trim()
                        .replace(',', ".")
                        .parse::<f64>()
                        .ok()
                });

            let mut kind = None;
            let mut year = None;
            for meta_el in card.select(&meta_sel) {
                let txt = meta_el.text().collect::<String>().trim().to_string();
                if year_re.is_match(&txt) {
                    year = txt.parse::<i32>().ok();
                } else if kind.is_none() && !txt.is_empty() {
                    kind = Some(txt);
                }
            }

            cards.push(AgoParsedCard {
                anime_id,
                title_ru,
                title_en,
                poster_url,
                year,
                score,
                kind,
            });
        }
        cards
    }

    pub fn parse_player_html(html: &str, referer: &str) -> Vec<VoiceoverOption> {
        let doc = Html::parse_document(html);
        let ep_sel = Selector::parse("[data-episode]").expect("valid selector");
        let prov_sel = Selector::parse("[data-player][data-translation-id]").expect("valid selector");

        let mut episodes_raw: Vec<(f64, String, String)> = Vec::new();
        let num_re = Regex::new(r"(\d+(?:\.\d+)?)").expect("valid regex");
        let mut seen_ep = std::collections::HashSet::new();

        for (idx, el) in doc.select(&ep_sel).enumerate() {
            let Some(ep_id) = el.value().attr("data-episode") else {
                continue;
            };
            if !seen_ep.insert(ep_id.to_string()) {
                continue;
            }
            let text = el.text().collect::<String>().trim().to_string();
            let aria = el
                .select(&Selector::parse("button[aria-label]").expect("valid"))
                .next()
                .and_then(|b| b.value().attr("aria-label"))
                .unwrap_or("");
            let ep_num = num_re
                .captures(aria)
                .or_else(|| num_re.captures(&text))
                .and_then(|c| c.get(1))
                .and_then(|m| m.as_str().parse::<f64>().ok())
                .unwrap_or((idx + 1) as f64);
            let title = if aria.is_empty() {
                format!("Серия {}", ep_num)
            } else {
                aria.replace("Выбрать ", "")
            };
            episodes_raw.push((ep_num, ep_id.to_string(), title));
        }

        // Collect unique translations (preferring Kodik links when available)
        let mut translations: BTreeMap<String, (String, Option<String>)> = BTreeMap::new();
        for el in doc.select(&prov_sel) {
            let Some(tr_id) = el.value().attr("data-translation-id") else {
                continue;
            };
            let tr_title = el
                .value()
                .attr("data-translation-title")
                .unwrap_or("Озвучка")
                .trim()
                .to_string();
            let player_url = el.value().attr("data-player").unwrap_or("");
            let is_kodik = el.value().attr("data-provider-slug") == Some("kodik")
                || player_url.contains("kodik");

            let entry = translations
                .entry(tr_id.to_string())
                .or_insert_with(|| (tr_title, None));
            if is_kodik {
                entry.1 = Some(player_url.to_string());
            }
        }

        if episodes_raw.is_empty() {
            // Movie / single video
            episodes_raw.push((1.0, String::new(), "Фильм / Выпуск".to_string()));
        }

        let mut voiceovers = Vec::new();
        for (tr_id, (tr_name, first_kodik_url)) in translations {
            let kind = if tr_name.to_lowercase().contains("субтитр") {
                VoiceoverKind::Sub
            } else {
                VoiceoverKind::Dub
            };
            let mut ep_list = Vec::with_capacity(episodes_raw.len());
            for (i, (num, ep_id, title)) in episodes_raw.iter().enumerate() {
                let ref_obj = AgoEpisodeRef {
                    ep_id: ep_id.clone(),
                    translation_id: tr_id.clone(),
                    direct_kodik_url: if i == 0 { first_kodik_url.clone() } else { None },
                    referer: referer.to_string(),
                };
                if let Ok(episode_ref) = serde_json::to_string(&ref_obj) {
                    ep_list.push(EpisodeInfo {
                        number: *num,
                        title: Some(title.clone()),
                        episode_ref,
                        preview_url: None,
                        duration_sec: None,
                        opening: None,
                        ending: None,
                    });
                }
            }
            ep_list.sort_by(|a, b| a.number.total_cmp(&b.number));
            voiceovers.push(VoiceoverOption {
                id: tr_id,
                name: tr_name,
                kind,
                episodes: ep_list,
            });
        }
        voiceovers
    }

    fn find_kodik_for_translation(html: &str, translation_id: &str) -> Option<String> {
        let doc = Html::parse_document(html);
        let sel = Selector::parse("[data-player][data-translation-id]").ok()?;
        for el in doc.select(&sel) {
            if el.value().attr("data-translation-id") == Some(translation_id) {
                let player = el.value().attr("data-player")?;
                let is_kodik = el.value().attr("data-provider-slug") == Some("kodik")
                    || player.contains("kodik");
                if is_kodik {
                    return Some(player.to_string());
                }
            }
        }
        None
    }
}

#[async_trait]
impl AnimeProvider for AnimeGoProvider {
    fn id(&self) -> &'static str {
        "animego"
    }

    fn display_name(&self) -> &'static str {
        "AnimeGO"
    }

    async fn search(&self, query: &str, cfg: &ProviderConfig) -> Result<Vec<ProviderSearchHit>> {
        let base = resolve_base_url(cfg, DEFAULT_BASE);
        let url = format!("{}/search/anime?q={}", base, urlencoding::encode(query.trim()));
        let html = self
            .http
            .get(&url)
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?;
        Ok(Self::parse_search_html(&html, base))
    }

    async fn latest(
        &self,
        page: u32,
        _limit: u32,
        cfg: &ProviderConfig,
    ) -> Result<Vec<AnimeSummary>> {
        let base = resolve_base_url(cfg, DEFAULT_BASE);
        let url = format!("{}/anime?page={}", base, page.max(1));
        let html = self
            .http
            .get(&url)
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?;
        Ok(Self::parse_cards_html(&html, base)
            .into_iter()
            .map(|c| AnimeSummary {
                anime_key: format!("animego:{}", c.anime_id),
                shikimori_id: None,
                mal_id: None,
                title_ru: c.title_ru,
                title_en: c.title_en,
                kind: c.kind,
                status: None,
                year: c.year,
                episodes_total: None,
                score: c.score,
                poster_url: c.poster_url,
                genres: vec![],
                source_hint: Some(format!("animego:{}", c.anime_id)),
            })
            .collect())
    }

    async fn get_voiceovers(
        &self,
        provider_anime_id: &str,
        cfg: &ProviderConfig,
    ) -> Result<Vec<VoiceoverOption>> {
        let base = resolve_base_url(cfg, DEFAULT_BASE);
        let url = format!("{}/player/{}", base, urlencoding::encode(provider_anime_id));
        let referer = format!("{}/", base);
        let resp: AgoPlayerResp = self
            .http
            .get(&url)
            .header("X-Requested-With", "XMLHttpRequest")
            .header("Referer", &referer)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        if resp.status != "success" {
            return Err(CoreError::Provider {
                provider: "animego".into(),
                message: "AnimeGO player returned non-success status".into(),
            });
        }
        let html = resp.data.map(|d| d.content).unwrap_or_default();
        Ok(Self::parse_player_html(&html, &referer))
    }

    async fn get_streams(
        &self,
        episode_ref: &str,
        cfg: &ProviderConfig,
    ) -> Result<Vec<StreamOption>> {
        let ref_obj: AgoEpisodeRef =
            serde_json::from_str(episode_ref).map_err(|e| CoreError::Provider {
                provider: "animego".into(),
                message: format!("Invalid episode_ref: {}", e),
            })?;

        let kodik_url = if let Some(u) = ref_obj.direct_kodik_url {
            u
        } else {
            let base = resolve_base_url(cfg, DEFAULT_BASE);
            let url = format!("{}/player/videos/{}", base, urlencoding::encode(&ref_obj.ep_id));
            let resp: AgoPlayerResp = self
                .http
                .get(&url)
                .header("X-Requested-With", "XMLHttpRequest")
                .header("Referer", &ref_obj.referer)
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            let html = resp.data.map(|d| d.content).unwrap_or_default();
            Self::find_kodik_for_translation(&html, &ref_obj.translation_id).ok_or_else(|| {
                CoreError::Provider {
                    provider: "animego".into(),
                    message: "No Kodik stream found for selected voiceover on this episode".into(),
                }
            })?
        };

        KodikProvider::extract_embed_streams(&self.http, &kodik_url, &ref_obj.referer).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_animego_search_and_player_fixtures() {
        let search_html = r#"
            <div class="ani-grid__item">
              <div class="rating-badge positive">8.3</div>
              <a class="ani-grid__item-picture" href="/anime/ne-izdevaysya-nagatoro-2203">
                <img class="image__img" src="https://img.animego.me/v/250x350/anime/test.webp" alt="Нагаторо">
              </a>
              <div class="ani-grid__item-body">
                <div class="fw-lighter small">Ijiranaide, Nagatoro-san</div>
                <div class="ani-grid__item-title">
                  <a href="/anime/ne-izdevaysya-nagatoro-2203">Не издевайся, Нагаторо</a>
                </div>
                <div class="ani-grid__item-genres">
                  <span class="ani-grid__item-genres__link">Сериал</span>
                  <span class="ani-grid__item-genres__link">2023</span>
                </div>
              </div>
            </div>
            <a href="/anime/top-250">Топ 250</a>
        "#;
        let hits = AnimeGoProvider::parse_search_html(search_html, "https://animego.org");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].provider_anime_id, "2203");
        assert_eq!(
            hits[0].poster_url.as_deref(),
            Some("https://img.animego.me/v/250x350/anime/test.webp")
        );
        assert_eq!(hits[0].year, Some(2023));
        assert_eq!(hits[0].title_en.as_deref(), Some("Ijiranaide, Nagatoro-san"));

        let player_html = r#"
            <div data-episode="28761"><button aria-label="Выбрать серию 1">1</button></div>
            <div data-episode="29006"><button aria-label="Выбрать серию 2">2</button></div>
            <button data-player="//kodikplayer.com/seria/1090551/hash/720p"
                    data-provider="19" data-provider-slug="kodik"
                    data-translation-id="2" data-translation-title="AniLibria"></button>
            <button data-player="//kodikplayer.com/seria/1090572/hash2/720p"
                    data-provider="19" data-provider-slug="kodik"
                    data-translation-id="81" data-translation-title="Dream Cast"></button>
        "#;
        let voices = AnimeGoProvider::parse_player_html(player_html, "https://animego.org/");
        assert_eq!(voices.len(), 2);
        assert_eq!(voices[0].episodes.len(), 2);
    }
}
