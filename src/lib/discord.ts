import { api, type DiscordPresencePayload } from "./api";
import { formatClock, pickAnimeTitle } from "./i18n";
import { isAndroidPlatform } from "./player";
import type { AnimeSummary, Lang, MangaSummary } from "./types";

export interface DiscordRpcConfig {
  enabled: boolean;
  clientId: string;
  defaultImage: string;
  privacyHideTitle: boolean;
  activityMode: "watching" | "playing";
}

const STORAGE_KEY = "hikari.discordRpc";

const DEFAULT_CONFIG: DiscordRpcConfig = {
  enabled: true,
  clientId: "",
  defaultImage: "hikari",
  privacyHideTitle: false,
  activityMode: "watching",
};

let lastSentActive = false;
let lastStaticKey = "";
let lastAnchorStartMs: number | null = null;
let lastReplayFn: (() => void) | null = null;
let cachedConfig: DiscordRpcConfig | null = null;
let focusBound = false;

function ensureFocusHook() {
  if (focusBound || isAndroidPlatform || typeof window === "undefined") return;
  focusBound = true;
  window.addEventListener("focus", () => {
    const cfg = getDiscordRpcConfig();
    if (!cfg.enabled || !cfg.clientId) return;
    lastStaticKey = "";
    lastReplayFn?.();
  });
}

export function getDiscordRpcConfig(): DiscordRpcConfig {
  if (cachedConfig) return { ...cachedConfig };
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) {
      cachedConfig = { ...DEFAULT_CONFIG };
      return { ...DEFAULT_CONFIG };
    }
    const parsed = JSON.parse(raw) as Partial<DiscordRpcConfig>;
    cachedConfig = {
      enabled: typeof parsed.enabled === "boolean" ? parsed.enabled : DEFAULT_CONFIG.enabled,
      clientId: typeof parsed.clientId === "string" ? parsed.clientId : "",
      defaultImage:
        typeof parsed.defaultImage === "string" ? parsed.defaultImage : DEFAULT_CONFIG.defaultImage,
      privacyHideTitle:
        typeof parsed.privacyHideTitle === "boolean"
          ? parsed.privacyHideTitle
          : DEFAULT_CONFIG.privacyHideTitle,
      activityMode:
        parsed.activityMode === "playing" || parsed.activityMode === "watching"
          ? parsed.activityMode
          : DEFAULT_CONFIG.activityMode,
    };
    return { ...cachedConfig };
  } catch {
    cachedConfig = { ...DEFAULT_CONFIG };
    return { ...DEFAULT_CONFIG };
  }
}

export function saveDiscordRpcConfig(config: DiscordRpcConfig): DiscordRpcConfig {
  const clean: DiscordRpcConfig = {
    enabled: Boolean(config.enabled),
    clientId: config.clientId.trim(),
    defaultImage: config.defaultImage.trim(),
    privacyHideTitle: Boolean(config.privacyHideTitle),
    activityMode: config.activityMode === "playing" ? "playing" : "watching",
  };
  cachedConfig = clean;
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(clean));
  } catch {
    // ignore storage errors
  }
  lastStaticKey = "";
  lastAnchorStartMs = null;
  if (!clean.enabled || !clean.clientId) {
    void clearDiscordPresence();
  } else if (lastReplayFn) {
    lastReplayFn();
  }
  return clean;
}

export async function clearDiscordPresence(): Promise<void> {
  if (isAndroidPlatform) return;
  lastStaticKey = "";
  lastAnchorStartMs = null;
  if (!lastSentActive) return;
  lastSentActive = false;
  await api.clearDiscordPresence().catch(() => {});
}

function dispatchPayload(
  staticKey: string,
  anchorStartMs: number | null,
  payload: DiscordPresencePayload,
) {
  ensureFocusHook();
  const seekChanged =
    anchorStartMs !== null &&
    (lastAnchorStartMs === null || Math.abs(anchorStartMs - lastAnchorStartMs) > 3500);

  if (staticKey === lastStaticKey && !seekChanged) {
    return;
  }

  lastStaticKey = staticKey;
  lastAnchorStartMs = anchorStartMs;
  lastSentActive = true;
  void api.setDiscordPresence(payload).catch(() => {});
}

function fallbackRpcImage(cfg: DiscordRpcConfig): string | null {
  const raw = cfg.defaultImage.trim();
  if (raw.length < 2 || raw.includes("missing_") || /\.avif(\?|$)/i.test(raw)) return null;
  if (raw.startsWith("https://") || raw.startsWith("http://")) return raw;
  return /^[a-zA-Z0-9_-]+$/.test(raw) ? raw : null;
}

function sanitizeRpcImage(
  url: string | null | undefined,
  cfg: DiscordRpcConfig,
): string | null {
  if (url) {
    const trimmed = url.trim();
    if (
      (trimmed.startsWith("https://") || trimmed.startsWith("http://")) &&
      !trimmed.includes("missing_") &&
      !/\.avif(\?|$)/i.test(trimmed)
    ) {
      return trimmed;
    }
  }
  return fallbackRpcImage(cfg);
}

function shikiButton(
  shikimoriId: number | null | undefined,
  lang: Lang,
): { label: string | null; url: string | null } {
  if (!shikimoriId || shikimoriId <= 0) {
    return { label: null, url: null };
  }
  return {
    label: lang === "en" ? "View on Shikimori" : "Открыть на Shikimori",
    url: `https://shikimori.one/animes/${shikimoriId}`,
  };
}

export function syncDiscordBrowsing(
  tab: "catalog" | "history" | "favorites" | "downloads" | "settings",
  query: string,
  lang: Lang,
): void {
  if (isAndroidPlatform) return;
  lastReplayFn = () => syncDiscordBrowsing(tab, query, lang);

  const cfg = getDiscordRpcConfig();
  if (!cfg.enabled || !cfg.clientId) {
    void clearDiscordPresence();
    return;
  }

  const en = lang === "en";
  let details = en ? "Browsing catalog" : "Выбирает аниме в каталоге";
  if (cfg.privacyHideTitle) {
    details = en ? "In Hikari" : "В приложении Hikari";
  } else if (tab === "catalog" && query.trim()) {
    details = en ? "Searching anime" : "Ищет аниме";
  } else if (tab === "history") {
    details = en ? "Viewing watch history" : "Просматривает историю";
  } else if (tab === "favorites") {
    details = en ? "Checking favorites" : "Смотрит избранное";
  } else if (tab === "downloads") {
    details = en ? "Managing downloads" : "Управляет загрузками";
  } else if (tab === "settings") {
    details = en ? "Configuring Hikari" : "В настройках";
  }

  const state = cfg.privacyHideTitle ? null : "Hikari";
  const img = fallbackRpcImage(cfg);
  const watching = cfg.activityMode !== "playing";
  const key = `browse|${cfg.clientId}|${img ?? ""}|${watching}|${cfg.privacyHideTitle}|${details}`;

  dispatchPayload(key, null, {
    clientId: cfg.clientId,
    details,
    state,
    largeImageUrl: img,
    largeText: "Hikari",
    smallText: null,
    startTimestampMs: null,
    endTimestampMs: null,
    buttonLabel: null,
    buttonUrl: null,
    watching,
    showTitleInStatus: false,
  });
}

export function syncDiscordDetails(
  anime: AnimeSummary,
  providerName: string | null | undefined,
  titleLang: Lang,
  lang: Lang,
): void {
  if (isAndroidPlatform) return;
  lastReplayFn = () => syncDiscordDetails(anime, providerName, titleLang, lang);

  const cfg = getDiscordRpcConfig();
  if (!cfg.enabled || !cfg.clientId) {
    void clearDiscordPresence();
    return;
  }

  const en = lang === "en";
  if (cfg.privacyHideTitle) {
    const img = fallbackRpcImage(cfg);
    const key = `details-private|${cfg.clientId}|${img ?? ""}|${en}`;
    dispatchPayload(key, null, {
      clientId: cfg.clientId,
      details: en ? "Choosing anime" : "Выбирает аниме",
      state: "Hikari",
      largeImageUrl: img,
      largeText: "Hikari",
      smallText: null,
      startTimestampMs: null,
      endTimestampMs: null,
      buttonLabel: null,
      buttonUrl: null,
      watching: true,
      showTitleInStatus: false,
    });
    return;
  }

  const title = pickAnimeTitle(anime, titleLang);
  const chooseLabel = en ? "Choosing episode" : "Выбирает серию";
  const state = providerName ? `${chooseLabel} · ${providerName}` : chooseLabel;
  const metaParts: string[] = [title];
  if (anime.score) metaParts.push(`★ ${anime.score.toFixed(1)}`);
  if (anime.year) metaParts.push(String(anime.year));
  const btn = shikiButton(anime.shikimoriId, lang);

  const useWatchingType = cfg.activityMode !== "playing";
  const img = sanitizeRpcImage(anime.posterUrl, cfg);
  const key = `details|${cfg.clientId}|${img ?? ""}|${cfg.activityMode}|${anime.animeKey}|${state}|${title}`;
  dispatchPayload(key, null, {
    clientId: cfg.clientId,
    details: title,
    state,
    largeImageUrl: img,
    largeText: metaParts.join(" · "),
    smallText: "Hikari",
    startTimestampMs: null,
    endTimestampMs: null,
    buttonLabel: btn.label,
    buttonUrl: btn.url,
    watching: useWatchingType,
    showTitleInStatus: true,
    malId: anime.malId,
    shikimoriId: anime.shikimoriId,
    titleEn: anime.titleEn,
    titleRu: anime.titleRu,
  });
}

export function syncDiscordWatching(params: {
  anime: AnimeSummary;
  titleLang: Lang;
  lang: Lang;
  episodeNum: number;
  voiceoverName: string;
  providerName: string;
  usingLocal: boolean;
  isPip: boolean;
  paused: boolean;
  timePos: number;
  duration: number;
}): void {
  if (isAndroidPlatform) return;
  lastReplayFn = () => syncDiscordWatching(params);

  const cfg = getDiscordRpcConfig();
  if (!cfg.enabled || !cfg.clientId) {
    void clearDiscordPresence();
    return;
  }

  const en = params.lang === "en";
  if (cfg.privacyHideTitle) {
    const state = params.paused
      ? en
        ? "Paused"
        : "На паузе"
      : en
        ? "Watching anime"
        : "Смотрит аниме";
    const img = fallbackRpcImage(cfg);
    const key = `watch-private|${cfg.clientId}|${img ?? ""}|${cfg.activityMode}|${params.paused}|${en}`;
    dispatchPayload(key, null, {
      clientId: cfg.clientId,
      details: en ? "Watching anime" : "Смотрит аниме",
      state,
      largeImageUrl: img,
      largeText: "Hikari",
      smallText: state,
      startTimestampMs: null,
      endTimestampMs: null,
      buttonLabel: null,
      buttonUrl: null,
      watching: cfg.activityMode !== "playing",
      showTitleInStatus: false,
    });
    return;
  }

  const title = pickAnimeTitle(params.anime, params.titleLang);
  const epWord = en ? `Ep. ${params.episodeNum}` : `Серия ${params.episodeNum}`;
  const srcPart = params.usingLocal
    ? en
      ? "Offline"
      : "Офлайн"
    : `${params.voiceoverName} · ${params.providerName}`;

  let state = `${epWord} · ${srcPart}`;
  if (params.isPip) {
    state += " · PiP";
  }

  let startTimestampMs: number | null = null;
  let endTimestampMs: number | null = null;
  let anchorStartMs: number | null = null;
  let smallText = en ? "Playing" : "Воспроизведение";

  if (params.paused) {
    const posStr = formatClock(params.timePos);
    const durStr = params.duration > 1 ? ` / ${formatClock(params.duration)}` : "";
    state = `⏸ ${epWord} (${posStr}${durStr}) · ${srcPart}`;
    smallText = en ? "Paused" : "На паузе";
  } else if (params.duration > 1) {
    const clampedPos = Math.max(0, Math.min(params.duration, params.timePos));
    const nowMs = Date.now();
    startTimestampMs = Math.round(nowMs - clampedPos * 1000);
    endTimestampMs = Math.round(startTimestampMs + params.duration * 1000);
    anchorStartMs = startTimestampMs;
  }

  const metaParts: string[] = [title];
  if (params.anime.score) metaParts.push(`★ ${params.anime.score.toFixed(1)}`);
  if (params.anime.year) metaParts.push(String(params.anime.year));
  const btn = shikiButton(params.anime.shikimoriId, params.lang);

  const useWatchingType = cfg.activityMode !== "playing";
  const img = sanitizeRpcImage(params.anime.posterUrl, cfg);
  const key = [
    "watch",
    cfg.clientId,
    img ?? "",
    cfg.activityMode,
    params.anime.animeKey,
    params.episodeNum,
    params.voiceoverName,
    params.providerName,
    params.usingLocal,
    params.isPip,
    params.paused,
    params.paused ? Math.floor(params.timePos / 5) : Math.round(params.duration),
    en,
  ].join("|");

  dispatchPayload(key, anchorStartMs, {
    clientId: cfg.clientId,
    details: title,
    state,
    largeImageUrl: img,
    largeText: metaParts.join(" · "),
    smallText,
    startTimestampMs,
    endTimestampMs,
    buttonLabel: btn.label,
    buttonUrl: btn.url,
    watching: useWatchingType,
    showTitleInStatus: true,
    malId: params.anime.malId,
    shikimoriId: params.anime.shikimoriId,
    titleEn: params.anime.titleEn,
    titleRu: params.anime.titleRu,
  });
}

export function syncDiscordReading(params: {
  manga: MangaSummary;
  titleLang: Lang;
  lang: Lang;
  chapterLabel: string;
  pageIndex: number;
  totalPages: number;
  providerName: string;
}): void {
  if (isAndroidPlatform) return;
  lastReplayFn = () => syncDiscordReading(params);

  const cfg = getDiscordRpcConfig();
  if (!cfg.enabled || !cfg.clientId) {
    void clearDiscordPresence();
    return;
  }

  const en = params.lang === "en";
  if (cfg.privacyHideTitle) {
    const img = fallbackRpcImage(cfg);
    const key = `read-private|${cfg.clientId}|${img ?? ""}|${en}`;
    dispatchPayload(key, null, {
      clientId: cfg.clientId,
      details: en ? "Reading manga" : "Читает мангу",
      state: "Hikari",
      largeImageUrl: img,
      largeText: "Hikari",
      smallText: null,
      startTimestampMs: null,
      endTimestampMs: null,
      buttonLabel: null,
      buttonUrl: null,
      watching: cfg.activityMode !== "playing",
      showTitleInStatus: false,
    });
    return;
  }

  const title = pickAnimeTitle(params.manga, params.titleLang);
  const chPart = en ? `Ch. ${params.chapterLabel}` : `Глава ${params.chapterLabel}`;
  const pagePart =
    params.totalPages > 0 ? ` (${params.pageIndex + 1}/${params.totalPages})` : "";
  const state = `${chPart}${pagePart} · ${params.providerName}`;
  const btn =
    params.manga.shikimoriId && params.manga.shikimoriId > 0
      ? {
          label: en ? "View on Shikimori" : "Открыть на Shikimori",
          url: `https://shikimori.one/mangas/${params.manga.shikimoriId}`,
        }
      : { label: null, url: null };

  const img = sanitizeRpcImage(params.manga.posterUrl, cfg);
  const key = [
    "read",
    cfg.clientId,
    img ?? "",
    cfg.activityMode,
    params.manga.mangaKey,
    params.chapterLabel,
    params.pageIndex,
    params.providerName,
    en,
  ].join("|");

  dispatchPayload(key, null, {
    clientId: cfg.clientId,
    details: title,
    state,
    largeImageUrl: img,
    largeText: title,
    smallText: en ? "Reading" : "Читает",
    startTimestampMs: null,
    endTimestampMs: null,
    buttonLabel: btn.label,
    buttonUrl: btn.url,
    watching: cfg.activityMode !== "playing",
    showTitleInStatus: true,
    malId: params.manga.malId,
    shikimoriId: params.manga.shikimoriId,
    titleEn: params.manga.titleEn,
    titleRu: params.manga.titleRu,
  });
}
