export interface AnimeSummary {
  animeKey: string;
  shikimoriId: number | null;
  malId: number | null;
  titleRu: string;
  titleEn: string | null;
  kind: string | null;
  status: string | null;
  year: number | null;
  episodesTotal: number | null;
  score: number | null;
  posterUrl: string | null;
  genres: string[];
  sourceHint: string | null;
}

export interface SkipSegment {
  start: number;
  stop: number;
}

export interface EpisodeInfo {
  number: number;
  title: string | null;
  episodeRef: string;
  previewUrl: string | null;
  durationSec: number | null;
  opening: SkipSegment | null;
  ending: SkipSegment | null;
}

export interface VoiceoverOption {
  id: string;
  name: string;
  kind: "dub" | "sub" | "raw";
  episodes: EpisodeInfo[];
}

export interface ProviderSourceMatch {
  providerId: string;
  providerName: string;
  providerAnimeId: string;
  title: string;
  voiceovers: VoiceoverOption[];
}

export interface AnimeDetails {
  summary: AnimeSummary;
  synopsis: string | null;
  sources: ProviderSourceMatch[];
}

export interface StreamOption {
  quality: string;
  height: number;
  url: string;
  format: "hls" | "mp4";
  headers: Record<string, string>;
  subtitlesUrl: string | null;
}

export interface StreamsResponse {
  localFilePath: string | null;
  streams: StreamOption[];
}

export interface WatchProgress {
  animeKey: string;
  lastEpisode: number;
  positionSec: number;
  durationSec: number;
  preferredProviderId: string | null;
  preferredVoiceoverId: string | null;
  preferredVoiceoverName: string | null;
  preferredQuality: string;
  updatedAt: number;
}

export interface HistoryEntry {
  progress: WatchProgress;
  anime: AnimeSummary | null;
}

export interface FavoriteEntry {
  animeKey: string;
  listStatus: string;
  watchedEpisodes: number;
  userScore: number | null;
  syncedShiki: boolean;
  updatedAt: number;
  anime: AnimeSummary | null;
}

export type DownloadStatus =
  | "queued"
  | "downloading"
  | "paused"
  | "completed"
  | "failed"
  | "cancelled";

export interface DownloadTask {
  id: string;
  animeKey: string;
  animeTitle: string;
  episodeNum: number;
  episodeTitle: string | null;
  providerId: string;
  voiceoverId: string;
  voiceoverName: string;
  quality: string;
  streamUrl: string;
  headers: Record<string, string>;
  filePath: string;
  status: DownloadStatus;
  progressPct: number;
  bytesDownloaded: number;
  totalBytes: number | null;
  errorMessage: string | null;
  createdAt: number;
  updatedAt: number;
}

export interface ProviderConfig {
  providerId: string;
  displayName: string;
  enabled: boolean;
  priority: number;
  baseUrl: string | null;
  apiToken: string | null;
}

export type Lang = "ru" | "en";

export interface AppSettings {
  mpvCacheMb: number;
  hwdec: string;
  downloadDir: string;
  maxConcurrentDownloads: number;
  pipOpacity: number;
  autoSkipOpening: boolean;
  language: Lang;
  titleLanguage: Lang;
}

export interface PipStatus {
  isPip: boolean;
  clickThrough: boolean;
}

export interface ShikimoriAuthInfo {
  userId: number | null;
  nickname: string | null;
  avatarUrl: string | null;
  accessToken: string;
  refreshToken: string;
  expiresAt: number;
}
