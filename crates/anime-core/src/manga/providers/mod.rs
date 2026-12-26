pub mod mangadex;
pub mod mangalib;
pub mod remanga;

use crate::error::Result;
use crate::manga::models::{ChapterInfo, MangaPage, MangaProviderSourceMatch, MangaSummary};
use crate::models::ProviderConfig;
use async_trait::async_trait;
use futures_util::future::join_all;
use reqwest::Client;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct MangaSearchHit {
    pub provider_id: String,
    pub provider_name: String,
    pub provider_manga_id: String,
    pub shikimori_id: Option<i64>,
    pub title_ru: String,
    pub title_en: Option<String>,
    pub kind: Option<String>,
    pub status: Option<String>,
    pub year: Option<i32>,
    pub poster_url: Option<String>,
    pub synopsis: Option<String>,
    pub genres: Vec<String>,
}

#[async_trait]
pub trait MangaProvider: Send + Sync {
    fn id(&self) -> &'static str;
    fn display_name(&self) -> &'static str;

    fn image_headers(&self) -> HashMap<String, String> {
        HashMap::new()
    }

    async fn search(
        &self,
        query: &str,
        cfg: &ProviderConfig,
    ) -> Result<Vec<MangaSearchHit>>;

    async fn latest(
        &self,
        page: u32,
        limit: u32,
        cfg: &ProviderConfig,
    ) -> Result<Vec<MangaSummary>>;

    async fn get_synopsis(
        &self,
        _provider_manga_id: &str,
        _cfg: &ProviderConfig,
    ) -> Result<Option<String>> {
        Ok(None)
    }

    async fn get_chapters(
        &self,
        provider_manga_id: &str,
        cfg: &ProviderConfig,
    ) -> Result<Vec<ChapterInfo>>;

    async fn get_pages(
        &self,
        chapter_ref: &str,
        cfg: &ProviderConfig,
    ) -> Result<Vec<MangaPage>>;
}

pub struct MangaProviderRegistry {
    providers: HashMap<&'static str, Arc<dyn MangaProvider>>,
}

impl MangaProviderRegistry {
    pub fn new() -> Result<Self> {
        let http = Client::builder()
            .user_agent("Hikari/0.1 (MangaReader; https://github.com/hikari-app)")
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(25))
            .build()?;

        let mut providers: HashMap<&'static str, Arc<dyn MangaProvider>> = HashMap::new();
        let ml = Arc::new(mangalib::MangaLibProvider::new(http.clone()));
        let rm = Arc::new(remanga::RemangaProvider::new(http.clone()));
        let md = Arc::new(mangadex::MangaDexProvider::new(http));
        providers.insert(ml.id(), ml);
        providers.insert(rm.id(), rm);
        providers.insert(md.id(), md);

        Ok(Self { providers })
    }

    pub fn get(&self, id: &str) -> Option<Arc<dyn MangaProvider>> {
        self.providers.get(id).cloned()
    }

    pub fn image_headers_for(&self, provider_id: Option<&str>) -> HashMap<String, String> {
        provider_id
            .and_then(|id| self.providers.get(id))
            .map(|p| p.image_headers())
            .unwrap_or_default()
    }

    pub async fn latest_enabled(
        &self,
        page: u32,
        limit: u32,
        configs: &[ProviderConfig],
    ) -> Vec<MangaSummary> {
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
                            tracing::warn!("MangaProvider {} latest failed: {}", cfg.provider_id, e);
                            vec![]
                        }
                    }
                })
            });

        let results = join_all(futs).await;
        let mut seen_keys = std::collections::HashSet::new();
        let mut out = Vec::new();
        for list in results {
            for item in list {
                if item.title_ru.trim().is_empty() {
                    continue;
                }
                if seen_keys.insert(item.manga_key.clone()) {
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
    ) -> Vec<MangaSummary> {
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
                            tracing::warn!("MangaProvider {} search failed: {}", cfg.provider_id, e);
                            vec![]
                        }
                    }
                })
            });

        let results = join_all(futs).await;
        let mut seen_keys = std::collections::HashSet::new();
        let mut out = Vec::new();
        for hits in results {
            for hit in hits {
                if hit.title_ru.trim().is_empty() {
                    continue;
                }
                let manga_key = format!("{}:{}", hit.provider_id, hit.provider_manga_id);
                if !seen_keys.insert(manga_key.clone()) {
                    continue;
                }
                out.push(MangaSummary {
                    manga_key,
                    shikimori_id: hit.shikimori_id,
                    mal_id: None,
                    title_ru: hit.title_ru,
                    title_en: hit.title_en,
                    kind: hit.kind,
                    status: hit.status,
                    year: hit.year,
                    chapters_total: None,
                    volumes_total: None,
                    score: None,
                    poster_url: hit.poster_url,
                    genres: hit.genres,
                    source_hint: Some(format!("{}:{}", hit.provider_id, hit.provider_manga_id)),
                });
            }
        }
        out
    }

    pub async fn resolve_sources(
        &self,
        title_ru: &str,
        title_en: Option<&str>,
        direct_provider: Option<(&str, &str)>,
        configs: &[ProviderConfig],
    ) -> (Vec<MangaProviderSourceMatch>, Option<String>) {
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
                    let res = tokio::time::timeout(Duration::from_secs(15), async {
                        if let Some(pid) = direct_id {
                            let (chapters_res, synopsis_res) = tokio::join!(
                                prov.get_chapters(&pid, &cfg),
                                prov.get_synopsis(&pid, &cfg)
                            );
                            let chapters = chapters_res.ok()?;
                            let synopsis = synopsis_res.ok().flatten();
                            return Some((
                                MangaProviderSourceMatch {
                                    provider_id: prov.id().to_string(),
                                    provider_name: prov.display_name().to_string(),
                                    provider_manga_id: pid,
                                    title: title_ru,
                                    chapters,
                                },
                                synopsis,
                            ));
                        }

                        let mut hits = prov.search(&title_ru, &cfg).await.unwrap_or_default();
                        if hits.is_empty() {
                            if let Some(en) = title_en.as_deref() {
                                hits = prov.search(en, &cfg).await.unwrap_or_default();
                            }
                        }
                        let best = pick_best_manga_hit(&hits, &title_ru, title_en.as_deref())?;
                        let chapters = prov
                            .get_chapters(&best.provider_manga_id, &cfg)
                            .await
                            .ok()?;
                        Some((
                            MangaProviderSourceMatch {
                                provider_id: prov.id().to_string(),
                                provider_name: prov.display_name().to_string(),
                                provider_manga_id: best.provider_manga_id.clone(),
                                title: best.title_ru.clone(),
                                chapters,
                            },
                            best.synopsis.clone(),
                        ))
                    })
                    .await;

                    match res {
                        Ok(matched) => matched,
                        Err(_) => {
                            tracing::warn!(
                                "MangaProvider {} timed out during resolve_sources",
                                cfg.provider_id
                            );
                            None
                        }
                    }
                })
            });

        let pairs: Vec<(MangaProviderSourceMatch, Option<String>)> =
            join_all(futs).await.into_iter().flatten().collect();

        let mut synopsis = None;
        let mut sources = Vec::with_capacity(pairs.len());
        for (src, syn) in pairs {
            if synopsis.is_none() && syn.as_deref().is_some_and(|s| !s.trim().is_empty()) {
                synopsis = syn;
            }
            sources.push(src);
        }
        (sources, synopsis)
    }
}

fn normalize_manga_title(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn pick_best_manga_hit<'a>(
    hits: &'a [MangaSearchHit],
    title_ru: &str,
    title_en: Option<&str>,
) -> Option<&'a MangaSearchHit> {
    if hits.is_empty() {
        return None;
    }
    let norm_ru = normalize_manga_title(title_ru);
    let norm_en = title_en.map(normalize_manga_title);

    hits.iter().max_by_key(|h| {
        let ht = normalize_manga_title(&h.title_ru);
        let mut score = 0i32;
        if ht == norm_ru {
            score += 100;
        } else if !norm_ru.is_empty() && (ht.contains(&norm_ru) || norm_ru.contains(&ht)) {
            score += 60;
        }
        if let (Some(en), Some(hen)) = (norm_en.as_deref(), h.title_en.as_deref()) {
            let hen_norm = normalize_manga_title(hen);
            if hen_norm == en {
                score += 90;
            } else if !en.is_empty() && (hen_norm.contains(en) || en.contains(&hen_norm)) {
                score += 50;
            }
        }
        score
    })
}
