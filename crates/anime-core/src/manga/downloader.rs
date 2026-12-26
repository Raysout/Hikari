use crate::db::{now_unix, Database};
use crate::error::Result;
use crate::manga::image_cache::MangaImageProxy;
use crate::manga::models::{MangaDownloadTask, MangaPage};
use crate::models::DownloadStatus;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::{Mutex, Semaphore};
use uuid::Uuid;

pub type MangaProgressCallback = Arc<dyn Fn(MangaDownloadTask) + Send + Sync>;

#[derive(Clone)]
pub struct MangaDownloadManager {
    db: Database,
    images: MangaImageProxy,
    semaphore: Arc<Semaphore>,
    active_flags: Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>,
}

impl MangaDownloadManager {
    pub fn new(db: Database, images: MangaImageProxy, max_concurrent: usize) -> Self {
        Self {
            db,
            images,
            semaphore: Arc::new(Semaphore::new(max_concurrent.max(1))),
            active_flags: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn enqueue(
        &self,
        manga_key: String,
        manga_title: String,
        provider_id: String,
        chapter_ref: String,
        chapter_num: f64,
        chapter_label: String,
        chapter_title: Option<String>,
        language: String,
        pages: Vec<MangaPage>,
        download_root: &Path,
        on_progress: Option<MangaProgressCallback>,
    ) -> Result<MangaDownloadTask> {
        let safe_title = sanitize_segment(&manga_title);
        let safe_ch = sanitize_segment(&chapter_label);
        let id = Uuid::new_v4().to_string();
        let short_id = &id[..8];
        let chapter_dir = download_root
            .join("Manga")
            .join(safe_title)
            .join(format!("ch_{}_{}", safe_ch, short_id));
        std::fs::create_dir_all(&chapter_dir)?;

        let ts = now_unix();
        let task = MangaDownloadTask {
            id,
            manga_key,
            manga_title,
            provider_id,
            chapter_ref,
            chapter_num,
            chapter_label,
            chapter_title,
            language,
            dir_path: chapter_dir.to_string_lossy().to_string(),
            status: DownloadStatus::Queued,
            pages_downloaded: 0,
            pages_total: pages.len() as i32,
            error_message: None,
            created_at: ts,
            updated_at: ts,
        };

        self.db.insert_manga_download(&task)?;
        self.spawn_worker(task.clone(), pages, on_progress).await;
        Ok(task)
    }

    pub async fn cancel(&self, id: &str) -> Result<()> {
        if let Some(flag) = self.active_flags.lock().await.get(id) {
            flag.store(true, Ordering::Relaxed);
        }
        self.db
            .update_manga_download_state(id, DownloadStatus::Cancelled, 0, 0, None)?;
        Ok(())
    }

    async fn spawn_worker(
        &self,
        mut task: MangaDownloadTask,
        pages: Vec<MangaPage>,
        on_progress: Option<MangaProgressCallback>,
    ) {
        let cancel_flag = Arc::new(AtomicBool::new(false));
        self.active_flags
            .lock()
            .await
            .insert(task.id.clone(), cancel_flag.clone());

        let db = self.db.clone();
        let images = self.images.clone();
        let sem = self.semaphore.clone();
        let flags = self.active_flags.clone();

        tokio::spawn(async move {
            let _permit = match sem.acquire_owned().await {
                Ok(p) => p,
                Err(_) => return,
            };

            let total = pages.len() as i32;
            task.status = DownloadStatus::Downloading;
            task.pages_total = total;
            let _ = db.update_manga_download_state(&task.id, DownloadStatus::Downloading, 0, total, None);
            if let Some(cb) = &on_progress {
                cb(task.clone());
            }

            let dir = std::path::PathBuf::from(&task.dir_path);
            let mut done = 0i32;
            let mut err_msg: Option<String> = None;

            for page in pages {
                if cancel_flag.load(Ordering::Relaxed) {
                    task.status = DownloadStatus::Cancelled;
                    let _ = db.update_manga_download_state(
                        &task.id,
                        DownloadStatus::Cancelled,
                        done,
                        total,
                        None,
                    );
                    if let Some(cb) = &on_progress {
                        cb(task.clone());
                    }
                    flags.lock().await.remove(&task.id);
                    return;
                }

                match images.fetch_image(&page.url, &page.headers).await {
                    Ok((bytes, _ct)) => {
                        let file_path = dir.join(format!("{:04}.img", page.index));
                        if let Err(e) = tokio::fs::write(&file_path, &bytes).await {
                            err_msg = Some(e.to_string());
                            break;
                        }
                        done += 1;
                        task.pages_downloaded = done;
                        task.updated_at = now_unix();
                        let _ = db.update_manga_download_state(
                            &task.id,
                            DownloadStatus::Downloading,
                            done,
                            total,
                            None,
                        );
                        if let Some(cb) = &on_progress {
                            cb(task.clone());
                        }
                    }
                    Err(e) => {
                        err_msg = Some(e.to_string());
                        break;
                    }
                }
            }

            if let Some(err) = err_msg {
                task.status = DownloadStatus::Failed;
                task.error_message = Some(err.clone());
                let _ = db.update_manga_download_state(
                    &task.id,
                    DownloadStatus::Failed,
                    done,
                    total,
                    Some(&err),
                );
            } else {
                task.status = DownloadStatus::Completed;
                task.pages_downloaded = total;
                let _ = db.update_manga_download_state(
                    &task.id,
                    DownloadStatus::Completed,
                    total,
                    total,
                    None,
                );
            }

            if let Some(cb) = &on_progress {
                cb(task.clone());
            }
            flags.lock().await.remove(&task.id);
        });
    }
}

pub fn list_local_chapter_pages(dir_path: &Path) -> Vec<MangaPage> {
    let Ok(entries) = std::fs::read_dir(dir_path) else {
        return vec![];
    };
    let mut paths: Vec<std::path::PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("img"))
        .collect();
    paths.sort();

    paths
        .into_iter()
        .enumerate()
        .map(|(index, p)| MangaPage {
            index,
            url: format!("local://{}", p.to_string_lossy()),
            headers: HashMap::new(),
        })
        .collect()
}

fn sanitize_segment(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    if trimmed.is_empty() {
        "manga".to_string()
    } else {
        trimmed.chars().take(60).collect()
    }
}
