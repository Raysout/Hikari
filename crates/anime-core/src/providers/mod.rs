pub mod anilibria;
pub mod animego;
pub mod animelib;
pub mod animevost;
pub mod kodik;
pub mod yummyanime;

use crate::error::Result;
use crate::models::{
    AnimeSummary, ProviderConfig, ProviderSourceMatch, StreamOption, VoiceoverOption,
};
use async_trait::async_trait;
use futures_util::future::join_all;
use reqwest::Client;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct ProviderSearchHit {
    pub provider_id: String,
    pub provider_name: String,
    pub provider_anime_id: String,
    pub shikimori_id: Option<i64>,
    pub title: String,
    pub title_en: Option<String>,
    pub poster_url: Option<String>,
    pub year: Option<i32>,
    pub episodes_total: Option<i32>,
}

#[async_trait]
pub trait AnimeProvider: Send + Sync {
    fn id(&self) -> &'static str;
    fn display_name(&self) -> &'static str;

    async fn search(
        &self,
        query: &str,
        cfg: &ProviderConfig,
    ) -> Result<Vec<ProviderSearchHit>>;

    async fn latest(
        &self,
        page: u32,
        limit: u32,
        cfg: &ProviderConfig,
    ) -> Result<Vec<AnimeSummary>>;

    async fn get_voiceovers(
        &self,
        provider_anime_id: &str,
        cfg: &ProviderConfig,
    ) -> Result<Vec<VoiceoverOption>>;

    async fn get_streams(
        &self,
        episode_ref: &str,
        cfg: &ProviderConfig,
    ) -> Result<Vec<StreamOption>>;
}

pub struct ProviderRegistry {
    providers: HashMap<&'static str, Arc<dyn AnimeProvider>>,
}

impl ProviderRegistry {
    pub fn new() -> Result<Self> {
        let http = Client::builder()
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36")
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(20))
            .build()?;

        let mut providers: HashMap<&'static str, Arc<dyn AnimeProvider>> = HashMap::new();
        let al = Arc::new(anilibria::AniLibriaProvider::new(http.clone()));
        let ya = Arc::new(yummyanime::YummyAnimeProvider::new(http.clone()));
        let av = Arc::new(animevost::AnimeVostProvider::new(http.clone()));
        let alib = Arc::new(animelib::AnimeLibProvider::new(http.clone()));
        let ago = Arc::new(animego::AnimeGoProvider::new(http.clone()));
        let kodik = Arc::new(kodik::KodikProvider::new(http));

        providers.insert(al.id(), al);
        providers.insert(ya.id(), ya);
        providers.insert(av.id(), av);
        providers.insert(alib.id(), alib);
        providers.insert(ago.id(), ago);
        providers.insert(kodik.id(), kodik);

        Ok(Self { providers })
    }

    pub fn get(&self, id: &str) -> Option<Arc<dyn AnimeProvider>> {
        self.providers.get(id).cloned()
    }

    pub async fn latest_enabled(
        &self,
        page: u32,
        limit: u32,
        configs: &[ProviderConfig],
    ) -> Vec<AnimeSummary> {
        let futs = configs
            .iter()
            .filter(|c| c.enabled)
            .filter_map(|cfg| {
                let prov = self.providers.get(cfg.provider_id.as_str())?.clone();
                let cfg = cfg.clone();
                Some(async move {
                    match prov.latest(page, limit, &cfg).await {
                        Ok(list) => list,
                        Err(e) => {
                            tracing::warn!("Provider {} latest failed: {}", cfg.provider_id, e);
                            vec![]
                        }
                    }
                })
            });

        let results = join_all(futs).await;
        let mut seen_keys = std::collections::HashSet::new();
        let mut seen_titles = std::collections::HashSet::new();
        let mut out = Vec::new();
        for list in results {
            for item in list {
                if !has_non_empty(item.poster_url.as_deref()) || item.title_ru.trim().is_empty() {
                    continue;
                }
                let norm = normalize_title(&item.title_ru);
                if seen_keys.insert(item.anime_key.clone()) && seen_titles.insert(norm) {
                    out.push(item);
                }
            }
        }
        out
    }

    pub async fn search_enabled(
        &self,
        query: &str,
        configs: &[ProviderConfig],
    ) -> Vec<AnimeSummary> {
        let futs = configs
            .iter()
            .filter(|c| c.enabled)
            .filter_map(|cfg| {
                let prov = self.providers.get(cfg.provider_id.as_str())?.clone();
                let cfg = cfg.clone();
                let q = query.to_string();
                Some(async move {
                    match prov.search(&q, &cfg).await {
                        Ok(hits) => hits,
                        Err(e) => {
                            tracing::warn!("Provider {} search failed: {}", cfg.provider_id, e);
                            vec![]
                        }
                    }
                })
            });

        let results = join_all(futs).await;
        let mut seen_keys = std::collections::HashSet::new();
        let mut seen_titles = std::collections::HashSet::new();
        let mut out = Vec::new();
        for hits in results {
            for hit in hits {
                if !has_non_empty(hit.poster_url.as_deref()) || hit.title.trim().is_empty() {
                    continue;
                }
                let anime_key = hit
                    .shikimori_id
                    .map(|id| format!("shiki:{}", id))
                    .unwrap_or_else(|| format!("{}:{}", hit.provider_id, hit.provider_anime_id));
                let norm = normalize_title(&hit.title);
                if !seen_keys.insert(anime_key.clone()) || !seen_titles.insert(norm) {
                    continue;
                }
                out.push(AnimeSummary {
                    anime_key,
                    shikimori_id: hit.shikimori_id,
                    mal_id: None,
                    title_ru: hit.title,
                    title_en: hit.title_en,
                    kind: None,
                    status: None,
                    year: hit.year,
                    episodes_total: hit.episodes_total,
                    score: None,
                    poster_url: hit.poster_url,
                    genres: vec![],
                    source_hint: Some(format!("{}:{}", hit.provider_id, hit.provider_anime_id)),
                });
            }
        }
        out
    }

    /// Resolve matching releases across all enabled providers for a given title.
    pub async fn resolve_sources(
        &self,
        title_ru: &str,
        title_en: Option<&str>,
        shikimori_id: Option<i64>,
        direct_provider: Option<(&str, &str)>,
        configs: &[ProviderConfig],
    ) -> Vec<ProviderSourceMatch> {
        let futs = configs
            .iter()
            .filter(|c| c.enabled)
            .filter_map(|cfg| {
                let prov = self.providers.get(cfg.provider_id.as_str())?.clone();
                let cfg = cfg.clone();
                let title_ru = title_ru.to_string();
                let title_en = title_en.map(str::to_string);
                let direct_id = direct_provider
                    .filter(|(pid, _)| *pid == cfg.provider_id)
                    .map(|(_, id)| id.to_string());

                Some(async move {
                    let res = tokio::time::timeout(std::time::Duration::from_secs(7), async {
                        if let Some(pid) = direct_id {
                            if let Ok(voiceovers) = prov.get_voiceovers(&pid, &cfg).await {
                                if !voiceovers.is_empty() {
                                    return Some(ProviderSourceMatch {
                                        provider_id: prov.id().to_string(),
                                        provider_name: prov.display_name().to_string(),
                                        provider_anime_id: pid,
                                        title: title_ru,
                                        poster_url: None,
                                        voiceovers,
                                    });
                                }
                            }
                        }

                        let mut hits = prov.search(&title_ru, &cfg).await.unwrap_or_default();
                        if hits.is_empty() {
                            if let Some(en) = title_en.as_deref() {
                                hits = prov.search(en, &cfg).await.unwrap_or_default();
                            }
                        }
                        let best = pick_best_hit(&hits, &title_ru, title_en.as_deref(), shikimori_id)?;
                        let voiceovers = prov
                            .get_voiceovers(&best.provider_anime_id, &cfg)
                            .await
                            .ok()?;
                        if voiceovers.is_empty() {
                            return None;
                        }
                        Some(ProviderSourceMatch {
                            provider_id: prov.id().to_string(),
                            provider_name: prov.display_name().to_string(),
                            provider_anime_id: best.provider_anime_id.clone(),
                            title: best.title.clone(),
                            poster_url: best.poster_url.clone(),
                            voiceovers,
                        })
                    })
                    .await;
                    match res {
                        Ok(matched) => matched,
                        Err(_) => {
                            tracing::warn!("Provider {} timed out during resolve_sources", cfg.provider_id);
                            None
                        }
                    }
                })
            });

        join_all(futs).await.into_iter().flatten().collect()
    }
}

fn has_non_empty(s: Option<&str>) -> bool {
    s.map(|v| !v.trim().is_empty()).unwrap_or(false)
}

/// Resolve a provider's base URL from user configuration with a trimmed default fallback.
pub(crate) fn resolve_base_url<'a>(cfg: &'a ProviderConfig, default: &'a str) -> &'a str {
    cfg.base_url
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or(default)
        .trim_end_matches('/')
}

/// Normalize protocol-relative URLs (`//example.com/...`) to `https://`.
pub fn normalize_scheme(url: &str) -> String {
    if url.starts_with("//") {
        format!("https:{}", url)
    } else {
        url.to_string()
    }
}

fn normalize_title(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn pick_best_hit<'a>(
    hits: &'a [ProviderSearchHit],
    title_ru: &str,
    title_en: Option<&str>,
    shikimori_id: Option<i64>,
) -> Option<&'a ProviderSearchHit> {
    if hits.is_empty() {
        return None;
    }
    if let Some(sid) = shikimori_id {
        if let Some(exact) = hits.iter().find(|h| h.shikimori_id == Some(sid)) {
            return Some(exact);
        }
    }
    let norm_ru = normalize_title(title_ru);
    let norm_en = title_en.map(normalize_title);

    hits.iter()
        .max_by_key(|h| {
            let ht = normalize_title(&h.title);
            let mut score = 0i32;
            if ht == norm_ru {
                score += 100;
            } else if ht.contains(&norm_ru) || norm_ru.contains(&ht) {
                score += 60;
            }
            if let (Some(en), Some(hen)) = (norm_en.as_deref(), h.title_en.as_deref()) {
                let hen_norm = normalize_title(hen);
                if hen_norm == en {
                    score += 90;
                } else if hen_norm.contains(en) || en.contains(&hen_norm) {
                    score += 50;
                }
            }
            score
        })
}
