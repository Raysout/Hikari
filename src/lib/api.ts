import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AnimeDetails,
  AnimeSummary,
  AppSettings,
  DownloadTask,
  FavoriteEntry,
  HistoryEntry,
  MangaDetails,
  MangaDownloadTask,
  MangaFavoriteEntry,
  MangaHistoryEntry,
  MangaPage,
  MangaSummary,
  PipStatus,
  ProviderConfig,
  ReadingProgress,
  ShikimoriAuthInfo,
  StreamsResponse,
  WatchProgress,
} from "./types";

const USE_HTTP_CUSTOM_SCHEME =
  typeof navigator !== "undefined" &&
  (/windows|android/i.test(navigator.userAgent));

export function mangaImageUrl(url: string | null | undefined, providerId?: string): string {
  if (!url) return "";
  const origin = USE_HTTP_CUSTOM_SCHEME
    ? "http://hikari-manga.localhost"
    : "hikari-manga://localhost";
  const provPart = providerId ? `&provider=${encodeURIComponent(providerId)}` : "";
  return `${origin}/page?url=${encodeURIComponent(url)}${provPart}`;
}

export interface DiscordPresencePayload {
  clientId: string;
  details: string;
  state: string | null;
  largeImageUrl: string | null;
  largeText: string | null;
  smallText: string | null;
  startTimestampMs: number | null;
  endTimestampMs: number | null;
  buttonLabel: string | null;
  buttonUrl: string | null;
  watching: boolean;
  showTitleInStatus: boolean;
  malId?: number | null;
  shikimoriId?: number | null;
  titleEn?: string | null;
  titleRu?: string | null;
}

export const api = {
  fetchCatalog: (params: {
    query?: string;
    order?: string;
    page?: number;
    sourceMode?: "shikimori" | "providers";
  }) =>
    invoke<AnimeSummary[]>("fetch_catalog", {
      query: params.query ?? null,
      order: params.order ?? "popularity",
      page: params.page ?? 1,
      sourceMode: params.sourceMode ?? "shikimori",
    }),

  getAnimeDetails: (anime: AnimeSummary) =>
    invoke<AnimeDetails>("get_anime_details", { anime }),

  getEpisodeStreams: (params: {
    providerId: string;
    episodeRef: string;
    animeKey: string;
    episodeNum: number;
    voiceoverId: string;
  }) => invoke<StreamsResponse>("get_episode_streams", params),

  saveWatchProgress: (progress: WatchProgress) =>
    invoke<void>("save_watch_progress", { progress }),

  getWatchProgress: (animeKey: string) =>
    invoke<WatchProgress | null>("get_watch_progress", { animeKey }),

  listHistory: (limit = 40) => invoke<HistoryEntry[]>("list_history", { limit }),

  setFavorite: (params: {
    animeKey: string;
    listStatus: string;
    watchedEpisodes: number;
    userScore?: number | null;
  }) =>
    invoke<void>("set_favorite", {
      animeKey: params.animeKey,
      listStatus: params.listStatus,
      watchedEpisodes: params.watchedEpisodes,
      userScore: params.userScore ?? null,
    }),

  listFavorites: () => invoke<FavoriteEntry[]>("list_favorites"),

  removeFavorite: (animeKey: string) =>
    invoke<void>("remove_favorite", { animeKey }),

  listProviders: () => invoke<ProviderConfig[]>("list_providers"),

  saveProvider: (config: ProviderConfig) =>
    invoke<void>("save_provider", { config }),

  getSettings: () => invoke<AppSettings>("get_settings"),

  saveSettings: (settings: AppSettings) =>
    invoke<void>("save_settings", { settings }),

  startDownload: (params: {
    animeKey: string;
    animeTitle: string;
    episodeNum: number;
    episodeTitle: string | null;
    providerId: string;
    voiceoverId: string;
    voiceoverName: string;
    quality: string;
    streamUrl: string;
    format: "hls" | "mp4";
    headers: Record<string, string>;
  }) => invoke<DownloadTask>("start_download", params),

  listDownloads: () => invoke<DownloadTask[]>("list_downloads"),

  cancelDownload: (id: string) => invoke<void>("cancel_download", { id }),

  deleteDownload: (id: string, deleteFile: boolean) =>
    invoke<void>("delete_download", { id, deleteFile }),

  togglePip: (enable?: boolean) =>
    invoke<PipStatus>("toggle_pip", { enable: enable ?? null }),

  setClickThrough: (enable?: boolean) =>
    invoke<PipStatus>("set_click_through", { enable: enable ?? null }),

  getPipStatus: () => invoke<PipStatus>("get_pip_status"),

  resizePipAspect: (width: number) =>
    invoke<void>("resize_pip_aspect", { width }),

  getShikiAuth: () => invoke<ShikimoriAuthInfo | null>("get_shiki_auth"),

  buildShikiAuthUrl: (clientId: string, redirectUri: string) =>
    invoke<string>("build_shiki_auth_url", { clientId, redirectUri }),

  completeShikiAuth: (params: {
    clientId: string;
    clientSecret: string;
    code: string;
    redirectUri: string;
  }) => invoke<ShikimoriAuthInfo>("complete_shiki_auth", params),

  logoutShiki: () => invoke<void>("logout_shiki"),

  syncShikiRate: (params: {
    shikimoriId: number;
    status: string;
    episodes: number;
    score?: number | null;
  }) =>
    invoke<void>("sync_shiki_rate", {
      shikimoriId: params.shikimoriId,
      status: params.status,
      episodes: params.episodes,
      score: params.score ?? null,
    }),

  onDownloadProgress: (cb: (task: DownloadTask) => void): Promise<UnlistenFn> =>
    listen<DownloadTask>("download-progress", (e) => cb(e.payload)),

  onPipStatusChanged: (cb: (status: PipStatus) => void): Promise<UnlistenFn> =>
    listen<PipStatus>("pip-status-changed", (e) => cb(e.payload)),

  onGlobalPlayPause: (cb: () => void): Promise<UnlistenFn> =>
    listen("global-play-pause", () => cb()),

  setDiscordPresence: (payload: DiscordPresencePayload) =>
    invoke<void>("set_discord_presence", { payload }),

  clearDiscordPresence: () => invoke<void>("clear_discord_presence"),

  openExternalUrl: (url: string) => invoke<void>("open_external_url", { url }),

  // ---- Manga ----

  fetchMangaCatalog: (params: {
    query?: string;
    order?: string;
    page?: number;
    sourceMode?: "shikimori" | "providers";
  }) =>
    invoke<MangaSummary[]>("fetch_manga_catalog", {
      query: params.query ?? null,
      order: params.order ?? "popularity",
      page: params.page ?? 1,
      sourceMode: params.sourceMode ?? "providers",
    }),

  getMangaDetails: (manga: MangaSummary) =>
    invoke<MangaDetails>("get_manga_details", { manga }),

  getMangaPages: (params: { providerId: string; chapterRef: string }) =>
    invoke<MangaPage[]>("get_manga_pages", params),

  saveReadingProgress: (progress: ReadingProgress) =>
    invoke<void>("save_reading_progress", { progress }),

  getReadingProgress: (mangaKey: string) =>
    invoke<ReadingProgress | null>("get_reading_progress", { mangaKey }),

  listMangaHistory: (limit = 40) =>
    invoke<MangaHistoryEntry[]>("list_manga_history", { limit }),

  setMangaFavorite: (params: {
    mangaKey: string;
    listStatus: string;
    readChapters: number;
    userScore?: number | null;
  }) =>
    invoke<void>("set_manga_favorite", {
      mangaKey: params.mangaKey,
      listStatus: params.listStatus,
      readChapters: params.readChapters,
      userScore: params.userScore ?? null,
    }),

  listMangaFavorites: () => invoke<MangaFavoriteEntry[]>("list_manga_favorites"),

  removeMangaFavorite: (mangaKey: string) =>
    invoke<void>("remove_manga_favorite", { mangaKey }),

  listMangaProviders: () => invoke<ProviderConfig[]>("list_manga_providers"),

  saveMangaProvider: (config: ProviderConfig) =>
    invoke<void>("save_manga_provider", { config }),

  syncShikiMangaRate: (params: {
    shikimoriId: number;
    status: string;
    chapters: number;
    score?: number | null;
  }) =>
    invoke<void>("sync_shiki_manga_rate", {
      shikimoriId: params.shikimoriId,
      status: params.status,
      chapters: params.chapters,
      score: params.score ?? null,
    }),

  startMangaDownload: (params: {
    mangaKey: string;
    mangaTitle: string;
    providerId: string;
    chapterRef: string;
    chapterNum: number;
    chapterLabel: string;
    chapterTitle: string | null;
    language: string;
  }) => invoke<MangaDownloadTask>("start_manga_download", params),

  listMangaDownloads: () => invoke<MangaDownloadTask[]>("list_manga_downloads"),

  cancelMangaDownload: (id: string) => invoke<void>("cancel_manga_download", { id }),

  deleteMangaDownload: (id: string, deleteFiles: boolean) =>
    invoke<void>("delete_manga_download", { id, deleteFiles }),

  onMangaDownloadProgress: (cb: (task: MangaDownloadTask) => void): Promise<UnlistenFn> =>
    listen<MangaDownloadTask>("manga-download-progress", (e) => cb(e.payload)),
};
