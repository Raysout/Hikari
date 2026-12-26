use crate::error::{CoreError, Result};
use reqwest::Client;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Clone)]
pub struct MangaImageProxy {
    http: Client,
    cache_dir: PathBuf,
}

impl MangaImageProxy {
    pub fn new(cache_dir: PathBuf) -> Result<Self> {
        let _ = std::fs::create_dir_all(&cache_dir);
        let http = Client::builder()
            .user_agent("Hikari/0.1 (MangaReader; https://github.com/hikari-app)")
            .connect_timeout(Duration::from_secs(12))
            .timeout(Duration::from_secs(30))
            .build()?;
        Ok(Self { http, cache_dir })
    }

    pub async fn fetch_image(
        &self,
        url: &str,
        headers: &HashMap<String, String>,
    ) -> Result<(Vec<u8>, String)> {
        let trimmed = url.trim();
        if let Some(local_path) = trimmed.strip_prefix("local://") {
            let bytes = tokio::fs::read(local_path).await?;
            let ct = sniff_content_type(&bytes, local_path);
            return Ok((bytes, ct));
        }
        if !trimmed.starts_with("https://") && !trimmed.starts_with("http://") {
            return Err(CoreError::InvalidInput("Only http/https/local image URLs are allowed".into()));
        }

        let cache_path = self.cache_path_for(trimmed);
        if let Ok(bytes) = tokio::fs::read(&cache_path).await {
            if !bytes.is_empty() {
                let ct = sniff_content_type(&bytes, trimmed);
                return Ok((bytes, ct));
            }
        }

        let mut req = self.http.get(trimmed);
        for (k, v) in headers {
            req = req.header(k.as_str(), v.as_str());
        }

        let resp = req.send().await?.error_for_status()?;
        let header_ct = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let bytes = resp.bytes().await?.to_vec();

        if !bytes.is_empty() {
            let tmp_path = cache_path.with_extension("tmp");
            if tokio::fs::write(&tmp_path, &bytes).await.is_ok() {
                let _ = tokio::fs::rename(&tmp_path, &cache_path).await;
            }
        }

        let ct = header_ct
            .filter(|s| s.starts_with("image/"))
            .unwrap_or_else(|| sniff_content_type(&bytes, trimmed));
        Ok((bytes, ct))
    }

    fn cache_path_for(&self, url: &str) -> PathBuf {
        let hash = fnv1a_128_hex(url.as_bytes());
        self.cache_dir.join(format!("{}.img", hash))
    }

    pub fn cache_dir(&self) -> &Path {
        &self.cache_dir
    }
}

pub fn decode_query_param(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=')?;
        if k == key {
            return urlencoding::decode(v).ok().map(|s| s.into_owned());
        }
    }
    None
}

fn fnv1a_128_hex(data: &[u8]) -> String {
    const OFFSET: u128 = 0x6c62272e07bb014262b821756295c58d;
    const PRIME: u128 = 0x0000000001000000000000000000013b;
    let mut h = OFFSET;
    for &b in data {
        h ^= b as u128;
        h = h.wrapping_mul(PRIME);
    }
    format!("{:032x}", h)
}

fn sniff_content_type(bytes: &[u8], url: &str) -> String {
    if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return "image/jpeg".to_string();
    }
    if bytes.len() >= 8 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" {
        return "image/png".to_string();
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return "image/webp".to_string();
    }
    if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
        let brand = &bytes[8..12];
        if brand == b"avif" || brand == b"avis" || brand == b"mif1" {
            return "image/avif".to_string();
        }
    }
    if bytes.len() >= 4 && (&bytes[0..4] == b"GIF8") {
        return "image/gif".to_string();
    }
    let lower = url.to_ascii_lowercase();
    if lower.contains(".png") {
        "image/png".to_string()
    } else if lower.contains(".webp") {
        "image/webp".to_string()
    } else if lower.contains(".avif") {
        "image/avif".to_string()
    } else if lower.contains(".gif") {
        "image/gif".to_string()
    } else {
        "image/jpeg".to_string()
    }
}
