use crate::db::{now_unix, Database};
use crate::error::{CoreError, Result};
use crate::models::{DownloadStatus, DownloadTask, StreamFormat};
use futures_util::StreamExt;
use reqwest::Client;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::{Mutex, Semaphore};
use uuid::Uuid;

pub type ProgressCallback = Arc<dyn Fn(DownloadTask) + Send + Sync>;

#[derive(Clone)]
pub struct DownloadManager {
    db: Database,
    http: Client,
    semaphore: Arc<Semaphore>,
    active_flags: Arc<Mutex<HashMap<String, Arc<std::sync::atomic::AtomicBool>>>>,
    ffmpeg_path: Option<PathBuf>,
}

impl DownloadManager {
    pub fn new(db: Database, max_concurrent: usize, ffmpeg_path: Option<PathBuf>) -> Result<Self> {
        let http = Client::builder()
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36")
            .connect_timeout(std::time::Duration::from_secs(15))
            .build()?;

        Ok(Self {
            db,
            http,
            semaphore: Arc::new(Semaphore::new(max_concurrent.max(1))),
            active_flags: Arc::new(Mutex::new(HashMap::new())),
            ffmpeg_path,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn enqueue(
        &self,
        anime_key: String,
        anime_title: String,
        episode_num: f64,
        episode_title: Option<String>,
        provider_id: String,
        voiceover_id: String,
        voiceover_name: String,
        quality: String,
        stream_url: String,
        format: StreamFormat,
        headers: HashMap<String, String>,
        download_dir: &Path,
        on_progress: Option<ProgressCallback>,
    ) -> Result<DownloadTask> {
        std::fs::create_dir_all(download_dir)?;
        let safe_title = sanitize_filename(&anime_title);
        let safe_voice = sanitize_filename(&voiceover_name);
        let ext = if format == StreamFormat::Hls && self.resolve_ffmpeg().is_none() {
            "ts"
        } else {
            "mp4"
        };
        let file_name = format!(
            "{}_ep{}_{}_{}.{}",
            safe_title, episode_num, safe_voice, quality, ext
        );
        let file_path = download_dir.join(file_name);
        let ts = now_unix();

        let task = DownloadTask {
            id: Uuid::new_v4().to_string(),
            anime_key,
            anime_title,
            episode_num,
            episode_title,
            provider_id,
            voiceover_id,
            voiceover_name,
            quality,
            stream_url,
            headers,
            file_path: file_path.to_string_lossy().to_string(),
            status: DownloadStatus::Queued,
            progress_pct: 0.0,
            bytes_downloaded: 0,
            total_bytes: None,
            error_message: None,
            created_at: ts,
            updated_at: ts,
        };

        self.db.insert_download(&task)?;
        self.spawn_worker(task.clone(), format, on_progress).await;
        Ok(task)
    }

    pub async fn cancel(&self, id: &str) -> Result<()> {
        if let Some(flag) = self.active_flags.lock().await.get(id) {
            flag.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.db
            .update_download_state(id, DownloadStatus::Cancelled, 0.0, 0, None, None)?;
        Ok(())
    }

    async fn spawn_worker(
        &self,
        task: DownloadTask,
        format: StreamFormat,
        on_progress: Option<ProgressCallback>,
    ) {
        let cancel_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.active_flags
            .lock()
            .await
            .insert(task.id.clone(), cancel_flag.clone());

        let mgr = self.clone();
        tokio::spawn(async move {
            let _permit = match mgr.semaphore.acquire().await {
                Ok(p) => p,
                Err(_) => return,
            };
            if cancel_flag.load(std::sync::atomic::Ordering::Relaxed) {
                return;
            }
            let _ = mgr.db.update_download_state(
                &task.id,
                DownloadStatus::Downloading,
                0.0,
                0,
                None,
                None,
            );
            let res = match format {
                StreamFormat::Mp4 => {
                    mgr.download_mp4(&task, &cancel_flag, on_progress.as_ref())
                        .await
                }
                StreamFormat::Hls => {
                    if let Some(ffmpeg) = mgr.resolve_ffmpeg() {
                        mgr.download_hls_ffmpeg(&ffmpeg, &task, &cancel_flag, on_progress.as_ref())
                            .await
                    } else {
                        mgr.download_hls_native(&task, &cancel_flag, on_progress.as_ref())
                            .await
                    }
                }
            };

            mgr.active_flags.lock().await.remove(&task.id);
            match res {
                Ok(bytes) => {
                    let _ = mgr.db.update_download_state(
                        &task.id,
                        DownloadStatus::Completed,
                        100.0,
                        bytes,
                        Some(bytes),
                        None,
                    );
                    if let Some(cb) = on_progress {
                        let mut done = task;
                        done.status = DownloadStatus::Completed;
                        done.progress_pct = 100.0;
                        done.bytes_downloaded = bytes;
                        cb(done);
                    }
                }
                Err(e) => {
                    if cancel_flag.load(std::sync::atomic::Ordering::Relaxed) {
                        let _ = std::fs::remove_file(&task.file_path);
                        return;
                    }
                    let msg = e.to_string();
                    let _ = mgr.db.update_download_state(
                        &task.id,
                        DownloadStatus::Failed,
                        0.0,
                        0,
                        None,
                        Some(&msg),
                    );
                    if let Some(cb) = on_progress {
                        let mut failed = task;
                        failed.status = DownloadStatus::Failed;
                        failed.error_message = Some(msg);
                        cb(failed);
                    }
                }
            }
        });
    }

    fn resolve_ffmpeg(&self) -> Option<PathBuf> {
        if let Some(p) = &self.ffmpeg_path {
            if p.exists() {
                return Some(p.clone());
            }
        }
        let candidate = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
        if let Ok(out) = std::process::Command::new(candidate).arg("-version").output() {
            if out.status.success() {
                return Some(PathBuf::from(candidate));
            }
        }
        None
    }

    async fn download_mp4(
        &self,
        task: &DownloadTask,
        cancel_flag: &std::sync::atomic::AtomicBool,
        on_progress: Option<&ProgressCallback>,
    ) -> Result<i64> {
        let mut req = self.http.get(&task.stream_url);
        for (k, v) in &task.headers {
            req = req.header(k, v);
        }
        let resp = req.send().await?.error_for_status()?;
        let total = resp.content_length().map(|v| v as i64);

        let mut file = tokio::fs::File::create(&task.file_path).await?;
        let mut stream = resp.bytes_stream();
        let mut downloaded: i64 = 0;
        let mut last_report = std::time::Instant::now();

        while let Some(chunk) = stream.next().await {
            if cancel_flag.load(std::sync::atomic::Ordering::Relaxed) {
                return Err(CoreError::Download("Cancelled".into()));
            }
            let bytes = chunk?;
            file.write_all(&bytes).await?;
            downloaded += bytes.len() as i64;
            if last_report.elapsed().as_millis() >= 400 {
                let pct = total
                    .map(|t| if t > 0 { (downloaded as f64 / t as f64) * 100.0 } else { 0.0 })
                    .unwrap_or(0.0);
                let _ = self.db.update_download_state(
                    &task.id,
                    DownloadStatus::Downloading,
                    pct,
                    downloaded,
                    total,
                    None,
                );
                if let Some(cb) = on_progress {
                    let mut snap = task.clone();
                    snap.status = DownloadStatus::Downloading;
                    snap.progress_pct = pct;
                    snap.bytes_downloaded = downloaded;
                    snap.total_bytes = total;
                    cb(snap);
                }
                last_report = std::time::Instant::now();
            }
        }
        file.flush().await?;
        Ok(downloaded)
    }

    async fn download_hls_ffmpeg(
        &self,
        ffmpeg: &Path,
        task: &DownloadTask,
        cancel_flag: &std::sync::atomic::AtomicBool,
        on_progress: Option<&ProgressCallback>,
    ) -> Result<i64> {
        let mut cmd = Command::new(ffmpeg);
        cmd.arg("-y");
        if !task.headers.is_empty() {
            let hdrs = task
                .headers
                .iter()
                .map(|(k, v)| format!("{}: {}", k, v))
                .collect::<Vec<_>>()
                .join("\r\n");
            cmd.arg("-headers").arg(format!("{}\r\n", hdrs));
        }
        cmd.arg("-i")
            .arg(&task.stream_url)
            .arg("-c")
            .arg("copy")
            .arg("-bsf:a")
            .arg("aac_adtstoasc")
            .arg("-progress")
            .arg("pipe:1")
            .arg(&task.file_path)
            .stdout(Stdio::piped())
            .stderr(Stdio::null());

        #[cfg(windows)]
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW

        let mut child = cmd.spawn()?;
        if let Some(stdout) = child.stdout.take() {
            let mut reader = BufReader::new(stdout).lines();
            let mut last_bytes = 0i64;
            while let Ok(Some(line)) = reader.next_line().await {
                if cancel_flag.load(std::sync::atomic::Ordering::Relaxed) {
                    let _ = child.kill().await;
                    return Err(CoreError::Download("Cancelled".into()));
                }
                if let Some(sz) = line.strip_prefix("total_size=") {
                    if let Ok(b) = sz.trim().parse::<i64>() {
                        last_bytes = b;
                    }
                } else if line.starts_with("progress=") {
                    let _ = self.db.update_download_state(
                        &task.id,
                        DownloadStatus::Downloading,
                        50.0,
                        last_bytes,
                        None,
                        None,
                    );
                    if let Some(cb) = on_progress {
                        let mut snap = task.clone();
                        snap.status = DownloadStatus::Downloading;
                        snap.progress_pct = 50.0;
                        snap.bytes_downloaded = last_bytes;
                        cb(snap);
                    }
                }
            }
        }
        let status = child.wait().await?;
        if !status.success() {
            return Err(CoreError::Download(format!("ffmpeg exited with {}", status)));
        }
        let meta = tokio::fs::metadata(&task.file_path).await?;
        Ok(meta.len() as i64)
    }

    /// Pure-Rust HLS downloader fallback (no external ffmpeg required).
    async fn download_hls_native(
        &self,
        task: &DownloadTask,
        cancel_flag: &std::sync::atomic::AtomicBool,
        on_progress: Option<&ProgressCallback>,
    ) -> Result<i64> {
        let mut playlist_url = task.stream_url.clone();
        let mut playlist_body = self.fetch_text(&playlist_url, &task.headers).await?;

        // If master playlist, pick the highest bandwidth variant
        if playlist_body.contains("#EXT-X-STREAM-INF") {
            if let Some(sub_url) = pick_best_variant(&playlist_url, &playlist_body) {
                playlist_url = sub_url;
                playlist_body = self.fetch_text(&playlist_url, &task.headers).await?;
            }
        }

        let segments = parse_hls_segments(&playlist_url, &playlist_body);
        if segments.is_empty() {
            return Err(CoreError::Download("HLS playlist has no segments".into()));
        }

        let mut file = tokio::fs::File::create(&task.file_path).await?;
        let total_segs = segments.len() as f64;
        let mut total_bytes: i64 = 0;

        for (idx, seg_url) in segments.into_iter().enumerate() {
            if cancel_flag.load(std::sync::atomic::Ordering::Relaxed) {
                return Err(CoreError::Download("Cancelled".into()));
            }
            let mut req = self.http.get(&seg_url);
            for (k, v) in &task.headers {
                req = req.header(k, v);
            }
            let bytes = req.send().await?.error_for_status()?.bytes().await?;
            file.write_all(&bytes).await?;
            total_bytes += bytes.len() as i64;

            if idx % 3 == 0 || idx + 1 == total_segs as usize {
                let pct = ((idx + 1) as f64 / total_segs) * 100.0;
                let _ = self.db.update_download_state(
                    &task.id,
                    DownloadStatus::Downloading,
                    pct,
                    total_bytes,
                    None,
                    None,
                );
                if let Some(cb) = on_progress {
                    let mut snap = task.clone();
                    snap.status = DownloadStatus::Downloading;
                    snap.progress_pct = pct;
                    snap.bytes_downloaded = total_bytes;
                    cb(snap);
                }
            }
        }
        file.flush().await?;
        Ok(total_bytes)
    }

    async fn fetch_text(&self, url: &str, headers: &HashMap<String, String>) -> Result<String> {
        let mut req = self.http.get(url);
        for (k, v) in headers {
            req = req.header(k, v);
        }
        Ok(req.send().await?.error_for_status()?.text().await?)
    }
}

fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            _ => c,
        })
        .collect();
    cleaned.trim().chars().take(60).collect()
}

fn resolve_rel_url(base: &str, rel: &str) -> String {
    if rel.starts_with("http://") || rel.starts_with("https://") {
        return rel.to_string();
    }
    if rel.starts_with('/') {
        if let Some(scheme_end) = base.find("://") {
            let after_scheme = &base[scheme_end + 3..];
            let host = after_scheme.split('/').next().unwrap_or("");
            return format!("{}{}{}", &base[..scheme_end + 3], host, rel);
        }
    }
    let clean_base = base.split('?').next().unwrap_or(base);
    if let Some(pos) = clean_base.rfind('/') {
        format!("{}/{}", &clean_base[..pos], rel)
    } else {
        rel.to_string()
    }
}

fn pick_best_variant(master_url: &str, body: &str) -> Option<String> {
    let mut best_bw = 0u64;
    let mut best_url = None;
    let mut next_bw = None;

    for line in body.lines().map(str::trim) {
        if line.starts_with("#EXT-X-STREAM-INF:") {
            let bw = line
                .split(',')
                .find_map(|part| part.trim().strip_prefix("BANDWIDTH="))
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(1);
            next_bw = Some(bw);
        } else if !line.is_empty() && !line.starts_with('#') {
            if let Some(bw) = next_bw.take() {
                if bw >= best_bw {
                    best_bw = bw;
                    best_url = Some(resolve_rel_url(master_url, line));
                }
            }
        }
    }
    best_url
}

fn parse_hls_segments(playlist_url: &str, body: &str) -> Vec<String> {
    body.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| resolve_rel_url(playlist_url, l))
        .collect()
}
