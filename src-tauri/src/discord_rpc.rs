use discord_rich_presence::{
    activity::{Activity, ActivityType, Assets, Button, StatusDisplayType, Timestamps},
    DiscordIpc, DiscordIpcClient,
};
use serde::Deserialize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DiscordPresencePayload {
    pub client_id: String,
    pub details: String,
    pub state: Option<String>,
    pub large_image_url: Option<String>,
    pub large_text: Option<String>,
    pub small_text: Option<String>,
    pub start_timestamp_ms: Option<i64>,
    pub end_timestamp_ms: Option<i64>,
    pub button_label: Option<String>,
    pub button_url: Option<String>,
    pub watching: bool,
    pub show_title_in_status: bool,
    #[serde(default)]
    pub mal_id: Option<i64>,
    #[serde(default)]
    pub shikimori_id: Option<i64>,
    #[serde(default)]
    pub title_en: Option<String>,
    #[serde(default)]
    pub title_ru: Option<String>,
}

enum RpcCommand {
    Update(Box<DiscordPresencePayload>),
    Clear,
}

#[derive(Clone)]
pub struct DiscordController {
    tx: Sender<RpcCommand>,
    seq: Arc<AtomicU64>,
}

impl DiscordController {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel::<RpcCommand>();
        let seq = Arc::new(AtomicU64::new(0));
        std::thread::Builder::new()
            .name("hikari-discord-rpc".to_string())
            .spawn(move || run_worker(rx))
            .ok();
        Self { tx, seq }
    }

    pub fn update(&self, payload: DiscordPresencePayload) -> u64 {
        let next = self.seq.fetch_add(1, Ordering::SeqCst) + 1;
        let _ = self.tx.send(RpcCommand::Update(Box::new(payload)));
        next
    }

    pub fn update_if_seq(&self, expected_seq: u64, payload: DiscordPresencePayload) {
        if self.seq.load(Ordering::SeqCst) == expected_seq {
            let _ = self.tx.send(RpcCommand::Update(Box::new(payload)));
        }
    }

    pub fn clear(&self) {
        self.seq.fetch_add(1, Ordering::SeqCst);
        let _ = self.tx.send(RpcCommand::Clear);
    }
}

fn trim_chars(input: &str, max_chars: usize) -> String {
    input.trim().chars().take(max_chars).collect()
}

fn non_empty_min2(input: Option<&str>, max_chars: usize) -> Option<String> {
    let raw = input?.trim();
    let count = raw.chars().count();
    if count < 2 {
        return None;
    }
    Some(raw.chars().take(max_chars).collect())
}

fn is_http_url(url: &str) -> bool {
    let trimmed = url.trim();
    trimmed.starts_with("https://") || trimmed.starts_with("http://")
}

fn valid_large_image(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.chars().count() < 2 || trimmed.contains("missing_") {
        return None;
    }
    if is_http_url(trimmed)
        || trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Some(trim_chars(trimmed, 256));
    }
    None
}

fn build_activity(payload: &DiscordPresencePayload) -> Activity<'_> {
    let mut act = Activity::new().activity_type(if payload.watching {
        ActivityType::Watching
    } else {
        ActivityType::Playing
    });

    if payload.show_title_in_status {
        act = act.status_display_type(StatusDisplayType::Details);
    }

    let details_owned = non_empty_min2(Some(&payload.details), 128)
        .unwrap_or_else(|| "Hikari Anime".to_string());
    act = act.details(details_owned);

    if let Some(st) = non_empty_min2(payload.state.as_deref(), 128) {
        act = act.state(st);
    }

    if let (Some(start), Some(end)) = (payload.start_timestamp_ms, payload.end_timestamp_ms) {
        if end > start {
            act = act.timestamps(Timestamps::new().start(start).end(end));
        }
    }

    if let Some(img) = valid_large_image(payload.large_image_url.as_deref()) {
        let mut assets = Assets::new().large_image(img);
        if let Some(lt) = non_empty_min2(payload.large_text.as_deref(), 128) {
            assets = assets.large_text(lt);
        }
        if let Some(st) = non_empty_min2(payload.small_text.as_deref(), 128) {
            assets = assets.small_text(st);
        }
        act = act.assets(assets);
    }

    if let (Some(lbl), Some(url)) = (
        non_empty_min2(payload.button_label.as_deref(), 32),
        payload.button_url.as_deref().filter(|u| is_http_url(u)),
    ) {
        act = act.buttons(vec![Button::new(lbl, trim_chars(url, 512))]);
    }

    act
}

fn close_client(client: &mut Option<DiscordIpcClient>, connected: &mut bool) {
    if let Some(mut c) = client.take() {
        if *connected {
            let _ = c.clear_activity();
            let _ = c.close();
        }
    }
    *connected = false;
}

fn run_worker(rx: mpsc::Receiver<RpcCommand>) {
    let mut client: Option<DiscordIpcClient> = None;
    let mut active_client_id = String::new();
    let mut connected = false;
    let mut pending_payload: Option<DiscordPresencePayload> = None;
    let mut needs_retry = false;
    let mut last_retry = Instant::now() - Duration::from_secs(30);

    loop {
        let wait = if needs_retry && pending_payload.is_some() {
            Duration::from_secs(15)
        } else {
            Duration::from_secs(3600)
        };

        let msg = match rx.recv_timeout(wait) {
            Ok(first) => {
                let mut latest = first;
                while let Ok(newer) = rx.try_recv() {
                    latest = newer;
                }
                Some(latest)
            }
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => {
                close_client(&mut client, &mut connected);
                break;
            }
        };

        if let Some(cmd) = msg {
            match cmd {
                RpcCommand::Clear => {
                    pending_payload = None;
                    needs_retry = false;
                    close_client(&mut client, &mut connected);
                    active_client_id.clear();
                    continue;
                }
                RpcCommand::Update(payload) => {
                    let payload = *payload;
                    let cid = payload.client_id.trim().to_string();
                    if cid.is_empty() {
                        pending_payload = None;
                        needs_retry = false;
                        close_client(&mut client, &mut connected);
                        active_client_id.clear();
                        continue;
                    }
                    if cid != active_client_id {
                        close_client(&mut client, &mut connected);
                        active_client_id = cid;
                        last_retry = Instant::now() - Duration::from_secs(30);
                    }
                    pending_payload = Some(payload);
                    needs_retry = true;
                }
            }
        }

        let Some(ref payload) = pending_payload else {
            continue;
        };

        if !connected {
            if last_retry.elapsed() < Duration::from_secs(12) {
                continue;
            }
            last_retry = Instant::now();
            let mut ipc = DiscordIpcClient::new(&active_client_id);
            match ipc.connect() {
                Ok(()) => {
                    client = Some(ipc);
                    connected = true;
                }
                Err(_) => {
                    needs_retry = true;
                    continue;
                }
            }
        }

        if let Some(ref mut ipc) = client {
            let act = build_activity(payload);
            if ipc.set_activity(act).is_err() {
                if ipc.reconnect().is_ok() {
                    let retry_act = build_activity(payload);
                    if ipc.set_activity(retry_act).is_err() {
                        close_client(&mut client, &mut connected);
                        needs_retry = true;
                    } else {
                        needs_retry = false;
                    }
                } else {
                    close_client(&mut client, &mut connected);
                    needs_retry = true;
                }
            } else {
                needs_retry = false;
            }
        }
    }
}
