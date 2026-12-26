<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { onBackButtonPress } from "@tauri-apps/api/app";
  import { api } from "./lib/api";
  import { getDict } from "./lib/i18n";
  import { isAndroidPlatform, listenVoiceSearchShortcut } from "./lib/player";
  import {
    focusElement,
    focusFirstInScope,
    initTvMode,
    restoreFocusBookmark,
    saveFocusBookmark,
    setTvBackHandler,
    startTvNavigation,
    subscribeTvMode,
  } from "./lib/tvNav";
  import { syncDiscordBrowsing } from "./lib/discord";
  import {
    applyAccentPreset,
    getSidebarCollapsed,
    getStoredAccent,
    setSidebarCollapsed,
  } from "./lib/theme";
  import type {
    AnimeDetails,
    AnimeSummary,
    AppSettings,
    ChapterInfo,
    DownloadTask,
    EpisodeInfo,
    HistoryEntry,
    Lang,
    MangaDetails,
    MangaDownloadTask,
    MangaHistoryEntry,
    MangaProviderSourceMatch,
    MangaSummary,
    MediaMode,
    ProviderSourceMatch,
    ReadingMode,
    StreamOption,
    VoiceoverOption,
  } from "./lib/types";
  import TitleBar from "./components/TitleBar.svelte";
  import CatalogView from "./components/CatalogView.svelte";
  import DetailsModal from "./components/DetailsModal.svelte";
  import PlayerOverlay from "./components/PlayerOverlay.svelte";
  import DownloadsView from "./components/DownloadsView.svelte";
  import HistoryFavoritesView from "./components/HistoryFavoritesView.svelte";
  import SettingsView from "./components/SettingsView.svelte";
  import MangaCatalogView from "./components/MangaCatalogView.svelte";
  import MangaDetailsModal from "./components/MangaDetailsModal.svelte";
  import MangaReaderOverlay from "./components/MangaReaderOverlay.svelte";
  import MangaLibraryView from "./components/MangaLibraryView.svelte";
  import MangaDownloadsView from "./components/MangaDownloadsView.svelte";

  type Tab = "catalog" | "history" | "favorites" | "downloads" | "settings";

  let mediaMode = $state<MediaMode>("anime");
  let tvMode = $state(false);
  let tvExitHint = $state(false);
  let tvExitTimer: number | null = null;
  let tab = $state<Tab>("catalog");
  const isPhoneLayout = $derived(isAndroidPlatform && !tvMode);
  let sidebarCollapsed = $state<boolean>(getSidebarCollapsed());
  let catalogItems = $state<AnimeSummary[]>([]);
  let catalogLoading = $state(true);
  let catalogLoadingMore = $state(false);
  let catalogHasMore = $state(true);
  let catalogError = $state<string | null>(null);
  let query = $state("");
  let order = $state("popularity");
  let page = $state(1);
  let sourceMode = $state<"shikimori" | "providers">("providers");
  let catalogReqId = 0;

  let historyEntries = $state<HistoryEntry[]>([]);
  let favoriteKeys = $state<Set<string>>(new Set());

  let selectedAnime = $state<AnimeSummary | null>(null);
  let downloads = $state<DownloadTask[]>([]);
  let settings = $state<AppSettings>({
    mpvCacheMb: 64,
    hwdec: "auto-safe",
    downloadDir: "",
    maxConcurrentDownloads: 2,
    pipOpacity: 0.95,
    autoSkipOpening: false,
    language: "ru",
    titleLanguage: "ru",
  });

  const lang = $derived<Lang>(settings.language === "en" ? "en" : "ru");
  const titleLang = $derived<Lang>(settings.titleLanguage === "en" ? "en" : "ru");
  const t = $derived(getDict(lang));

  let activePlayer = $state<{
    details: AnimeDetails;
    source: ProviderSourceMatch;
    voiceover: VoiceoverOption;
    episode: EpisodeInfo;
    preferredQuality: string;
    startSec: number;
  } | null>(null);

  // Manga state
  let mangaItems = $state<MangaSummary[]>([]);
  let mangaLoading = $state(false);
  let mangaLoadingMore = $state(false);
  let mangaHasMore = $state(true);
  let mangaError = $state<string | null>(null);
  let mangaQuery = $state("");
  let mangaOrder = $state("popularity");
  let mangaSourceMode = $state<"shikimori" | "providers">("providers");
  let mangaPage = $state(1);
  let mangaReqId = 0;
  let mangaHistory = $state<MangaHistoryEntry[]>([]);
  let mangaFavoriteKeys = $state<Set<string>>(new Set());
  let selectedManga = $state<MangaSummary | null>(null);
  let activeReader = $state<{
    details: MangaDetails;
    source: MangaProviderSourceMatch;
    chapters: ChapterInfo[];
    chapter: ChapterInfo;
    startPage: number;
    readingMode: ReadingMode;
  } | null>(null);

  let unlistenDownloads: (() => void) | null = null;
  let unlistenMangaDownloads: (() => void) | null = null;
  let stopTvNav: (() => void) | null = null;
  let unsubTvMode: (() => void) | null = null;
  let unlistenVoiceShortcut: (() => void) | null = null;
  let mangaDownloads = $state<MangaDownloadTask[]>([]);

  function handleGlobalLinkClick(e: MouseEvent) {
    const target = e.target as HTMLElement | null;
    const anchor = target?.closest("a[href]") as HTMLAnchorElement | null;
    if (!anchor) return;
    const href = anchor.getAttribute("href")?.trim();
    if (!href) return;
    if (href.startsWith("https://") || href.startsWith("http://")) {
      e.preventDefault();
      void api.openExternalUrl(href).catch(() => {});
    }
  }

  async function toggleQuickLang() {
    const nextLang: Lang = lang === "ru" ? "en" : "ru";
    const updated: AppSettings = {
      ...settings,
      language: nextLang,
      titleLanguage: nextLang,
    };
    settings = updated;
    await api.saveSettings(updated).catch(() => {});
  }

  async function loadCatalog(
    q = query,
    ord = order,
    pg = 1,
    mode: "shikimori" | "providers" = sourceMode,
  ) {
    const reqId = ++catalogReqId;
    catalogLoading = true;
    catalogLoadingMore = false;
    catalogError = null;
    catalogHasMore = true;
    page = pg;
    try {
      const items = await api.fetchCatalog({
        query: q,
        order: ord,
        page: pg,
        sourceMode: mode,
      });
      if (reqId !== catalogReqId) return;
      catalogItems = items;
      if (items.length === 0) {
        catalogHasMore = false;
      }
    } catch (e) {
      if (reqId !== catalogReqId) return;
      catalogError = String(e);
      catalogHasMore = false;
    } finally {
      if (reqId === catalogReqId) {
        catalogLoading = false;
      }
    }
  }

  async function loadMoreCatalog() {
    if (catalogLoading || catalogLoadingMore || !catalogHasMore) return;
    const reqId = catalogReqId;
    const nextPage = page + 1;
    catalogLoadingMore = true;
    catalogError = null;
    try {
      const batch = await api.fetchCatalog({
        query,
        order,
        page: nextPage,
        sourceMode,
      });
      if (reqId !== catalogReqId) return;

      const existing = new Set(
        catalogItems.map((a) => `${a.animeKey}::${a.sourceHint ?? ""}`),
      );
      const fresh = batch.filter((a) => {
        const key = `${a.animeKey}::${a.sourceHint ?? ""}`;
        if (existing.has(key)) return false;
        existing.add(key);
        return true;
      });

      if (batch.length === 0 || fresh.length === 0) {
        catalogHasMore = false;
      } else {
        catalogItems = [...catalogItems, ...fresh];
        page = nextPage;
      }
    } catch (e) {
      if (reqId !== catalogReqId) return;
      catalogError = String(e);
    } finally {
      if (reqId === catalogReqId) {
        catalogLoadingMore = false;
      }
    }
  }

  async function refreshDownloads() {
    downloads = await api.listDownloads().catch(() => []);
  }

  async function refreshLibraryState() {
    const [hist, favs] = await Promise.all([
      api.listHistory(12).catch(() => []),
      api.listFavorites().catch(() => []),
    ]);
    historyEntries = hist;
    favoriteKeys = new Set(favs.map((f) => f.animeKey));
  }

  async function toggleQuickFavorite(anime: AnimeSummary) {
    const next = new Set(favoriteKeys);
    if (next.has(anime.animeKey)) {
      await api.removeFavorite(anime.animeKey);
      next.delete(anime.animeKey);
    } else {
      await api.setFavorite({
        animeKey: anime.animeKey,
        listStatus: "watching",
        watchedEpisodes: 0,
      });
      next.add(anime.animeKey);
    }
    favoriteKeys = next;
  }

  async function loadMangaCatalog(
    q = mangaQuery,
    ord = mangaOrder,
    pg = 1,
    mode: "shikimori" | "providers" = mangaSourceMode,
  ) {
    const reqId = ++mangaReqId;
    mangaLoading = true;
    mangaLoadingMore = false;
    mangaError = null;
    mangaHasMore = true;
    mangaPage = pg;
    try {
      const items = await api.fetchMangaCatalog({
        query: q,
        order: ord,
        page: pg,
        sourceMode: mode,
      });
      if (reqId !== mangaReqId) return;
      mangaItems = items;
      if (items.length === 0) {
        mangaHasMore = false;
      }
    } catch (e) {
      if (reqId !== mangaReqId) return;
      mangaError = String(e);
      mangaHasMore = false;
    } finally {
      if (reqId === mangaReqId) {
        mangaLoading = false;
      }
    }
  }

  async function loadMoreMangaCatalog() {
    if (mangaLoading || mangaLoadingMore || !mangaHasMore) return;
    const reqId = mangaReqId;
    const nextPage = mangaPage + 1;
    mangaLoadingMore = true;
    mangaError = null;
    try {
      const batch = await api.fetchMangaCatalog({
        query: mangaQuery,
        order: mangaOrder,
        page: nextPage,
        sourceMode: mangaSourceMode,
      });
      if (reqId !== mangaReqId) return;
      const existing = new Set(mangaItems.map((m) => m.mangaKey));
      const fresh = batch.filter((m) => !existing.has(m.mangaKey));
      if (batch.length === 0 || fresh.length === 0) {
        mangaHasMore = false;
      } else {
        mangaItems = [...mangaItems, ...fresh];
        mangaPage = nextPage;
      }
    } catch (e) {
      if (reqId !== mangaReqId) return;
      mangaError = String(e);
    } finally {
      if (reqId === mangaReqId) {
        mangaLoadingMore = false;
      }
    }
  }

  async function refreshMangaLibraryState() {
    const [hist, favs, dls] = await Promise.all([
      api.listMangaHistory(12).catch(() => []),
      api.listMangaFavorites().catch(() => []),
      api.listMangaDownloads().catch(() => []),
    ]);
    mangaHistory = hist;
    mangaFavoriteKeys = new Set(favs.map((f) => f.mangaKey));
    mangaDownloads = dls;
  }

  async function refreshMangaDownloads() {
    mangaDownloads = await api.listMangaDownloads().catch(() => []);
  }

  function readOfflineMangaTask(task: MangaDownloadTask) {
    const ch: ChapterInfo = {
      id: task.id,
      volume: null,
      chapter: task.chapterNum,
      chapterLabel: task.chapterLabel,
      title: task.chapterTitle,
      language: task.language,
      scanlationGroup: null,
      pagesCount: task.pagesTotal,
      publishedAt: null,
      chapterRef: task.chapterRef,
    };
    const src: MangaProviderSourceMatch = {
      providerId: task.providerId,
      providerName: task.providerId,
      providerMangaId: task.mangaKey,
      title: task.mangaTitle,
      chapters: [ch],
    };
    const det: MangaDetails = {
      summary: {
        mangaKey: task.mangaKey,
        shikimoriId: null,
        malId: null,
        titleRu: task.mangaTitle,
        titleEn: null,
        kind: null,
        status: null,
        year: null,
        chaptersTotal: null,
        volumesTotal: null,
        score: null,
        posterUrl: null,
        genres: [],
        sourceHint: null,
      },
      synopsis: null,
      sources: [src],
    };
    activeReader = {
      details: det,
      source: src,
      chapters: [ch],
      chapter: ch,
      startPage: 0,
      readingMode: "webtoon",
    };
  }

  async function toggleQuickMangaFavorite(manga: MangaSummary) {
    const next = new Set(mangaFavoriteKeys);
    if (next.has(manga.mangaKey)) {
      await api.removeMangaFavorite(manga.mangaKey);
      next.delete(manga.mangaKey);
    } else {
      await api.setMangaFavorite({
        mangaKey: manga.mangaKey,
        listStatus: "reading",
        readChapters: 0,
      });
      next.add(manga.mangaKey);
    }
    mangaFavoriteKeys = next;
  }

  function switchMediaMode(mode: MediaMode) {
    if (mediaMode === mode) return;
    mediaMode = mode;
    if (mode === "manga") {
      void refreshMangaLibraryState();
      if (mangaItems.length === 0 && !mangaLoading) {
        void loadMangaCatalog();
      }
    }
  }

  async function handleDownloadFromPlayer(
    stream: StreamOption,
    ep: EpisodeInfo,
    voice: VoiceoverOption,
    src: ProviderSourceMatch,
  ) {
    if (!activePlayer) return;
    await api.startDownload({
      animeKey: activePlayer.details.summary.animeKey,
      animeTitle: activePlayer.details.summary.titleRu,
      episodeNum: ep.number,
      episodeTitle: ep.title,
      providerId: src.providerId,
      voiceoverId: voice.id,
      voiceoverName: voice.name,
      quality: stream.quality,
      streamUrl: stream.url,
      format: stream.format,
      headers: stream.headers,
    });
    await refreshDownloads();
  }

  function playOfflineTask(task: DownloadTask) {
    const ep: EpisodeInfo = {
      number: task.episodeNum,
      title: task.episodeTitle,
      episodeRef: "",
      previewUrl: null,
      durationSec: null,
      opening: null,
      ending: null,
    };
    const voiceover: VoiceoverOption = {
      id: task.voiceoverId,
      name: task.voiceoverName,
      kind: "dub",
      episodes: [ep],
    };
    const source: ProviderSourceMatch = {
      providerId: task.providerId,
      providerName: task.providerId,
      providerAnimeId: task.animeKey,
      title: task.animeTitle,
      voiceovers: [voiceover],
    };
    const details: AnimeDetails = {
      summary: {
        animeKey: task.animeKey,
        shikimoriId: null,
        malId: null,
        titleRu: task.animeTitle,
        titleEn: null,
        kind: null,
        status: null,
        year: null,
        episodesTotal: null,
        score: null,
        posterUrl: null,
        genres: [],
        sourceHint: null,
      },
      synopsis: null,
      sources: [source],
    };
    activePlayer = {
      details,
      source,
      voiceover,
      episode: ep,
      preferredQuality: task.quality,
      startSec: 0,
    };
  }

  function openAnimeDetails(anime: AnimeSummary) {
    if (tvMode) saveFocusBookmark("catalog");
    selectedAnime = anime;
  }

  function closeAnimeDetails() {
    selectedAnime = null;
    refreshLibraryState();
    if (tvMode) {
      window.setTimeout(() => {
        if (!restoreFocusBookmark("catalog")) {
          focusFirstInScope(".content");
        }
      }, 30);
    }
  }

  function handleBackNavigation() {
    if (activePlayer || activeReader) {
      window.dispatchEvent(new CustomEvent("hikari-android-back"));
      return;
    }
    if (selectedAnime) {
      closeAnimeDetails();
      return;
    }
    if (selectedManga) {
      selectedManga = null;
      refreshMangaLibraryState();
      return;
    }
    if (tab !== "catalog") {
      tab = "catalog";
      if (tvMode) {
        window.setTimeout(() => focusFirstInScope(".content"), 40);
      }
      return;
    }
    if (tvMode) {
      const activeEl = document.activeElement as HTMLElement | null;
      const inSidebar = Boolean(activeEl?.closest(".sidebar"));
      if (!inSidebar) {
        const activeNav = document.querySelector<HTMLElement>(".sidebar .nav-btn.active");
        if (activeNav) {
          focusElement(activeNav);
          return;
        }
      }
      if (!tvExitHint) {
        tvExitHint = true;
        if (tvExitTimer) window.clearTimeout(tvExitTimer);
        tvExitTimer = window.setTimeout(() => {
          tvExitHint = false;
        }, 2500);
      }
    }
  }

  onMount(async () => {
    document.addEventListener("click", handleGlobalLinkClick);
    applyAccentPreset(getStoredAccent(), false);

    unsubTvMode = subscribeTvMode((enabled) => {
      tvMode = enabled;
      if (enabled && mediaMode === "manga") {
        mediaMode = "anime";
        selectedManga = null;
        activeReader = null;
      }
    });
    stopTvNav = startTvNavigation();
    setTvBackHandler(handleBackNavigation);
    await initTvMode();

    settings = await api.getSettings().catch(() => settings);
    await Promise.all([loadCatalog(), refreshDownloads(), refreshLibraryState()]);
    if (tvMode) {
      window.setTimeout(() => {
        if (!focusFirstInScope(".content")) {
          focusFirstInScope(".sidebar");
        }
      }, 80);
    }
    unlistenDownloads = await api.onDownloadProgress((task) => {
      const idx = downloads.findIndex((d) => d.id === task.id);
      if (idx >= 0) {
        downloads[idx] = task;
      } else {
        downloads = [task, ...downloads];
      }
    });
    unlistenMangaDownloads = await api.onMangaDownloadProgress((task) => {
      const idx = mangaDownloads.findIndex((d) => d.id === task.id);
      if (idx >= 0) {
        mangaDownloads[idx] = task;
      } else {
        mangaDownloads = [task, ...mangaDownloads];
      }
    });
    unlistenVoiceShortcut = await listenVoiceSearchShortcut(() => {
      if (activePlayer || activeReader) return;
      selectedAnime = null;
      tab = "catalog";
      window.setTimeout(() => {
        window.dispatchEvent(new CustomEvent("hikari-voice-search"));
      }, 60);
    });
  });

  onDestroy(() => {
    document.removeEventListener("click", handleGlobalLinkClick);
    unlistenDownloads?.();
    unlistenMangaDownloads?.();
    unlistenVoiceShortcut?.();
    stopTvNav?.();
    unsubTvMode?.();
    setTvBackHandler(null);
    if (tvExitTimer) window.clearTimeout(tvExitTimer);
  });

  const shouldInterceptBack = $derived(
    isAndroidPlatform &&
      (activePlayer !== null ||
        activeReader !== null ||
        selectedAnime !== null ||
        selectedManga !== null ||
        tab !== "catalog" ||
        (tvMode && !tvExitHint)),
  );

  $effect(() => {
    if (!shouldInterceptBack) return;
    let active = true;
    let listener: { unregister: () => Promise<void> } | null = null;
    onBackButtonPress(() => {
      handleBackNavigation();
    })
      .then((l) => {
        if (!active) {
          l.unregister().catch(() => {});
        } else {
          listener = l;
        }
      })
      .catch(() => {});

    return () => {
      active = false;
      listener?.unregister().catch(() => {});
    };
  });

  function toggleSidebar() {
    sidebarCollapsed = !sidebarCollapsed;
    setSidebarCollapsed(sidebarCollapsed);
  }

  const activeTabTitle = $derived.by(() => {
    switch (tab) {
      case "catalog":
        return t.navCatalog;
      case "history":
        return t.navHistory;
      case "favorites":
        return t.navFavorites;
      case "downloads":
        return t.navDownloads;
      case "settings":
        return t.navSettings;
    }
  });

  const activeDownloadsCount = $derived(
    mediaMode === "manga"
      ? mangaDownloads.filter((d) => d.status === "downloading" || d.status === "queued").length
      : downloads.filter((d) => d.status === "downloading" || d.status === "queued").length,
  );

  $effect(() => {
    if (!isAndroidPlatform && !activePlayer && !activeReader && !selectedAnime && !selectedManga) {
      syncDiscordBrowsing(tab, mediaMode === "manga" ? mangaQuery : query, lang);
    }
  });
</script>

{#if activePlayer}
  <PlayerOverlay
    details={activePlayer.details}
    initialSource={activePlayer.source}
    initialVoiceover={activePlayer.voiceover}
    initialEpisode={activePlayer.episode}
    initialQuality={activePlayer.preferredQuality}
    startSec={activePlayer.startSec}
    {settings}
    {tvMode}
    onClose={() => {
      activePlayer = null;
      refreshLibraryState();
      if (tvMode) {
        window.setTimeout(() => {
          if (!restoreFocusBookmark("catalog")) {
            focusFirstInScope(".content");
          }
        }, 50);
      }
    }}
    onDownloadCurrent={handleDownloadFromPlayer}
  />
{:else if activeReader && !tvMode}
  <MangaReaderOverlay
    details={activeReader.details}
    source={activeReader.source}
    chapters={activeReader.chapters}
    initialChapter={activeReader.chapter}
    startPage={activeReader.startPage}
    initialMode={activeReader.readingMode}
    {lang}
    {titleLang}
    onClose={() => {
      activeReader = null;
      refreshMangaLibraryState();
    }}
  />
{:else}
  <div class="app-frame {isPhoneLayout ? 'is-mobile' : ''} {tvMode ? 'is-tv-frame' : ''}">
    {#if !isAndroidPlatform && !tvMode}
      <TitleBar
        query={mediaMode === "manga" ? mangaQuery : query}
        {lang}
        {mediaMode}
        onMediaModeChange={switchMediaMode}
        onToggleLang={toggleQuickLang}
        onSearchSubmit={(q) => {
          tab = "catalog";
          if (mediaMode === "manga") {
            mangaQuery = q;
            loadMangaCatalog(q, mangaOrder, 1, mangaSourceMode);
          } else {
            query = q;
            loadCatalog(q, order, 1, sourceMode);
          }
        }}
      />
    {:else if isPhoneLayout}
      <header class="mobile-header">
        <div class="mh-brand">
          <img class="mh-icon" src="/icon.svg" alt="" />
          <span>Hikari</span>
          <div class="mh-mode">
            <button
              class={mediaMode === "anime" ? "active" : ""}
              onclick={() => switchMediaMode("anime")}
            >
              {t.modeAnime}
            </button>
            <button
              class={mediaMode === "manga" ? "active" : ""}
              onclick={() => switchMediaMode("manga")}
            >
              {t.modeManga}
            </button>
          </div>
        </div>
        <button class="mh-lang" onclick={toggleQuickLang}>
          <span class={lang === "ru" ? "active" : ""}>RU</span>
          <span>/</span>
          <span class={lang === "en" ? "active" : ""}>EN</span>
        </button>
      </header>
    {/if}

    <div class="shell">
      <aside class="sidebar {!isAndroidPlatform && !tvMode && sidebarCollapsed ? 'collapsed' : ''}">
        {#if tvMode}
          <div class="tv-brand">
            <img class="tv-brand-icon" src="/icon.svg" alt="" />
            <div class="tv-brand-meta">
              <span class="tv-brand-name">Hikari</span>
              <span class="tv-brand-tag">Google TV</span>
            </div>
          </div>
        {/if}
        <nav>
          <button
            class="nav-btn {tab === 'catalog' ? 'active' : ''}"
            onclick={() => (tab = 'catalog')}
            title={t.navCatalog}
          >
            <span class="nav-label">
              <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                <rect x="3" y="3" width="7" height="7" rx="1.5" />
                <rect x="14" y="3" width="7" height="7" rx="1.5" />
                <rect x="3" y="14" width="7" height="7" rx="1.5" />
                <rect x="14" y="14" width="7" height="7" rx="1.5" />
              </svg>
              <span class="nav-text">{t.navCatalog}</span>
            </span>
          </button>

          <button
            class="nav-btn {tab === 'history' ? 'active' : ''}"
            onclick={() => (tab = 'history')}
            title={t.navHistory}
          >
            <span class="nav-label">
              <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                <circle cx="12" cy="12" r="9" />
                <path d="M12 7v5l3 2" />
              </svg>
              <span class="nav-text">{t.navHistory}</span>
            </span>
          </button>

          <button
            class="nav-btn {tab === 'favorites' ? 'active' : ''}"
            onclick={() => (tab = 'favorites')}
            title={t.navFavorites}
          >
            <span class="nav-label">
              <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                <path d="M12 20.5 4.9 13.8a4.8 4.8 0 0 1 6.8-6.8L12 7.4l.3-.4a4.8 4.8 0 0 1 6.8 6.8z" />
              </svg>
              <span class="nav-text">{t.navFavorites}</span>
            </span>
          </button>

          <button
            class="nav-btn {tab === 'downloads' ? 'active' : ''}"
            onclick={() => (tab = 'downloads')}
            title={t.navDownloads}
          >
            <span class="nav-label">
              <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                <path d="M12 3v12m0 0-4-4m4 4 4-4M4 19h16" />
              </svg>
              <span class="nav-text">{t.navDownloads}</span>
            </span>
            {#if activeDownloadsCount > 0}
              <span class="badge">{activeDownloadsCount}</span>
            {/if}
          </button>

          <button
            class="nav-btn {tab === 'settings' ? 'active' : ''}"
            onclick={() => (tab = 'settings')}
            title={t.navSettings}
          >
            <span class="nav-label">
              <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                <circle cx="12" cy="12" r="3" />
                <path d="M19.4 15a1.6 1.6 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.6 1.6 0 0 0-1.8-.3 1.6 1.6 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.2a1.6 1.6 0 0 0-1-1.5 1.6 1.6 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.6 1.6 0 0 0 .3-1.8 1.6 1.6 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.2a1.6 1.6 0 0 0 1.5-1 1.6 1.6 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.6 1.6 0 0 0 1.8.3h.1a1.6 1.6 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.2a1.6 1.6 0 0 0 1 1.5 1.6 1.6 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.6 1.6 0 0 0-.3 1.8v.1a1.6 1.6 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.2a1.6 1.6 0 0 0-1.4 1z" />
              </svg>
              <span class="nav-text">{t.navSettings}</span>
            </span>
          </button>
        </nav>

        {#if tvMode}
          <button class="tv-lang-btn" onclick={toggleQuickLang}>
            <span class={lang === "ru" ? "active" : ""}>RU</span>
            <span class="sep">/</span>
            <span class={lang === "en" ? "active" : ""}>EN</span>
          </button>
        {:else if !isAndroidPlatform}
          <button
            class="collapse-btn"
            onclick={toggleSidebar}
            title={sidebarCollapsed ? t.sidebarExpand : t.sidebarCollapse}
          >
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
              {#if sidebarCollapsed}
                <path d="m9 6 6 6-6 6" />
              {:else}
                <path d="m15 6-6 6 6 6" />
              {/if}
            </svg>
            <span class="nav-text">{t.sidebarCollapse}</span>
          </button>
        {/if}
      </aside>

      <main class="content">
        {#if tab === "catalog"}
          {#if mediaMode === "manga" && !tvMode}
            <MangaCatalogView
              items={mangaItems}
              history={mangaHistory}
              favoriteKeys={mangaFavoriteKeys}
              {lang}
              {titleLang}
              loading={mangaLoading}
              loadingMore={mangaLoadingMore}
              hasMore={mangaHasMore}
              error={mangaError}
              bind:query={mangaQuery}
              bind:order={mangaOrder}
              bind:sourceMode={mangaSourceMode}
              onSearch={loadMangaCatalog}
              onLoadMore={loadMoreMangaCatalog}
              onSelect={(m) => (selectedManga = m)}
              onToggleFavorite={toggleQuickMangaFavorite}
            />
          {:else}
            <CatalogView
              items={catalogItems}
              history={historyEntries}
              {favoriteKeys}
              {lang}
              {titleLang}
              {tvMode}
              loading={catalogLoading}
              loadingMore={catalogLoadingMore}
              hasMore={catalogHasMore}
              error={catalogError}
              bind:query
              bind:order
              bind:sourceMode
              onSearch={loadCatalog}
              onLoadMore={loadMoreCatalog}
              onSelect={openAnimeDetails}
              onToggleFavorite={toggleQuickFavorite}
            />
          {/if}
        {:else if tab === "history" || tab === "favorites"}
          {#if mediaMode === "manga" && !tvMode}
            <MangaLibraryView
              mode={tab}
              {lang}
              {titleLang}
              onOpenManga={(m) => (selectedManga = m)}
            />
          {:else}
            <HistoryFavoritesView
              mode={tab}
              {lang}
              {titleLang}
              onOpenAnime={openAnimeDetails}
            />
          {/if}
        {:else if tab === "downloads"}
          {#if mediaMode === "manga" && !tvMode}
            <MangaDownloadsView
              downloads={mangaDownloads}
              {lang}
              onRefresh={refreshMangaDownloads}
              onReadOffline={readOfflineMangaTask}
            />
          {:else}
            <DownloadsView
              {downloads}
              {lang}
              onRefresh={refreshDownloads}
              onPlayOffline={playOfflineTask}
            />
          {/if}
        {:else}
          <SettingsView {settings} {tvMode} onSettingsSaved={(s) => (settings = s)} />
        {/if}
      </main>
    </div>

    {#if tvExitHint}
      <div class="tv-exit-toast">{t.tvExitToast}</div>
    {/if}
  </div>

  {#if selectedAnime}
    <DetailsModal
      anime={selectedAnime}
      {lang}
      {titleLang}
      {tvMode}
      onClose={closeAnimeDetails}
      onPlay={(ctx) => {
        selectedAnime = null;
        activePlayer = ctx;
      }}
      onDownloadQueued={refreshDownloads}
    />
  {/if}

  {#if selectedManga}
    <MangaDetailsModal
      manga={selectedManga}
      {lang}
      {titleLang}
      onClose={() => {
        selectedManga = null;
        refreshMangaLibraryState();
      }}
      onRead={(ctx) => {
        selectedManga = null;
        activeReader = ctx;
      }}
      onDownloadQueued={refreshMangaDownloads}
    />
  {/if}
{/if}

<style>
  .app-frame {
    display: flex;
    flex-direction: column;
    width: 100%;
    height: 100%;
    background: var(--bg);
    border: 1px solid rgba(255, 255, 255, 0.06);
  }

  .shell {
    display: flex;
    flex: 1;
    min-height: 0;
    width: 100%;
    background:
      radial-gradient(ellipse 75% 42% at 55% -12%, rgba(var(--accent-rgb), 0.14), transparent 72%),
      var(--bg);
  }

  .sidebar {
    width: 204px;
    flex-shrink: 0;
    background: linear-gradient(180deg, rgba(19, 22, 34, 0.96) 0%, rgba(15, 18, 28, 0.98) 100%);
    border-right: 1px solid var(--border);
    padding: 16px 12px;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    gap: 16px;
    transition: width 0.18s ease, padding 0.18s ease;
  }

  .sidebar.collapsed {
    width: 68px;
    padding: 16px 8px;
    align-items: center;
  }

  .sidebar.collapsed nav {
    width: 100%;
  }

  .sidebar.collapsed .nav-btn {
    justify-content: center;
    padding: 10px 6px;
    position: relative;
  }

  .sidebar.collapsed .nav-text {
    display: none;
  }

  .sidebar.collapsed .badge {
    position: absolute;
    top: 4px;
    right: 6px;
    padding: 0 5px;
    font-size: 10px;
  }

  .collapse-btn {
    display: inline-flex;
    align-items: center;
    gap: 10px;
    padding: 8px 10px;
    border-radius: 9px;
    border: 1px solid var(--border);
    background: rgba(255, 255, 255, 0.03);
    color: var(--muted);
    font-size: 12.5px;
    transition: background 0.14s, color 0.14s, border-color 0.14s;
  }

  .sidebar.collapsed .collapse-btn {
    justify-content: center;
    width: 44px;
    padding: 8px;
  }

  .collapse-btn:hover {
    background: rgba(255, 255, 255, 0.07);
    border-color: rgba(var(--accent-rgb), 0.45);
    color: var(--text);
  }

  .collapse-btn svg {
    width: 15px;
    height: 15px;
    flex-shrink: 0;
  }

  nav {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .nav-btn {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 9px 12px;
    border-radius: 10px;
    text-align: left;
    font-size: 13.5px;
    color: var(--muted);
    transition: background 0.14s, color 0.14s;
  }

  .nav-label {
    display: inline-flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }

  .nav-text {
    white-space: nowrap;
  }

  .nav-label svg {
    width: 16px;
    height: 16px;
    flex-shrink: 0;
    opacity: 0.85;
  }

  .nav-btn:hover {
    background: rgba(255, 255, 255, 0.05);
    color: var(--text);
  }

  .nav-btn.active {
    background: linear-gradient(90deg, rgba(var(--accent-rgb), 0.22), rgba(var(--accent-rgb), 0.06));
    border-left: 3px solid var(--accent);
    color: #fff;
    font-weight: 600;
  }

  .nav-btn.active svg {
    color: var(--accent-hover);
    opacity: 1;
  }

  .badge {
    padding: 1px 7px;
    border-radius: 999px;
    background: var(--accent);
    color: #fff;
    font-size: 11px;
  }

  .content {
    flex: 1;
    min-width: 0;
    height: 100%;
    overflow: hidden;
  }

  .mobile-header {
    display: none;
  }

  @media (max-width: 768px) {
    .app-frame {
      border: none;
    }

    .mobile-header {
      display: flex;
      align-items: center;
      justify-content: space-between;
      padding: calc(10px + env(safe-area-inset-top)) calc(16px + env(safe-area-inset-right)) 10px calc(16px + env(safe-area-inset-left));
      background: rgba(16, 19, 30, 0.96);
      border-bottom: 1px solid var(--border);
      flex-shrink: 0;
    }

    .mh-brand {
      display: flex;
      align-items: center;
      gap: 8px;
      font-weight: 700;
      font-size: 16px;
    }

    .mh-icon {
      width: 20px;
      height: 20px;
      border-radius: 5px;
      flex-shrink: 0;
    }

    .mh-lang {
      display: inline-flex;
      align-items: center;
      min-height: 34px;
      gap: 4px;
      padding: 6px 12px;
      border-radius: 999px;
      background: var(--surface-2);
      border: 1px solid var(--border);
      font-size: 12px;
      font-weight: 600;
      color: var(--muted);
    }

    .mh-lang .active {
      color: var(--accent-hover);
    }

    .shell {
      position: relative;
      flex-direction: column-reverse;
    }

    .sidebar {
      position: absolute;
      left: 0;
      right: 0;
      bottom: 0;
      z-index: 22;
      width: 100%;
      flex-direction: row;
      padding: 6px calc(8px + env(safe-area-inset-right)) calc(6px + env(safe-area-inset-bottom)) calc(8px + env(safe-area-inset-left));
      background: rgba(16, 19, 30, 0.96);
      border-right: none;
      border-top: 1px solid rgba(255, 255, 255, 0.1);
      gap: 0;
    }

    nav {
      flex-direction: row;
      width: 100%;
      justify-content: space-around;
      gap: 4px;
    }

    .nav-btn {
      flex: 1;
      justify-content: center;
      padding: 7px 4px;
      border-radius: 12px;
      position: relative;
      font-size: 11px;
    }

    .nav-btn.active {
      border-left: none;
      border-top: none;
      background: rgba(var(--accent-rgb), 0.18);
      box-shadow: inset 0 0 0 1px rgba(var(--accent-rgb), 0.35);
    }

    .nav-label {
      flex-direction: column;
      gap: 3px;
    }

    .badge {
      position: absolute;
      top: 2px;
      right: 12%;
    }

    .content {
      flex: 1;
      min-height: 0;
    }
  }

  .app-frame.is-mobile {
    border: none;
  }

  .app-frame.is-mobile .mobile-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: calc(10px + env(safe-area-inset-top)) calc(16px + env(safe-area-inset-right)) 10px calc(16px + env(safe-area-inset-left));
    background: rgba(16, 19, 30, 0.96);
    border-bottom: 1px solid var(--border);
    flex-shrink: 0;
  }

  .app-frame.is-mobile .mh-brand {
    display: flex;
    align-items: center;
    gap: 8px;
    font-weight: 700;
    font-size: 16px;
  }

  .app-frame.is-mobile .mh-icon {
    width: 20px;
    height: 20px;
    border-radius: 5px;
    flex-shrink: 0;
  }

  .app-frame.is-mobile .mh-lang {
    display: inline-flex;
    align-items: center;
    min-height: 34px;
    gap: 4px;
    padding: 6px 12px;
    border-radius: 999px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    font-size: 12px;
    font-weight: 600;
    color: var(--muted);
  }

  .app-frame.is-mobile .mh-lang .active {
    color: var(--accent-hover);
  }

  .app-frame.is-mobile .shell {
    position: relative;
    flex-direction: column-reverse;
  }

  .app-frame.is-mobile .sidebar {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    z-index: 22;
    width: 100%;
    flex-direction: row;
    padding: 6px calc(8px + env(safe-area-inset-right)) calc(6px + env(safe-area-inset-bottom)) calc(8px + env(safe-area-inset-left));
    background: rgba(16, 19, 30, 0.96);
    border-right: none;
    border-top: 1px solid rgba(255, 255, 255, 0.1);
    gap: 0;
  }

  .app-frame.is-mobile nav {
    flex-direction: row;
    width: 100%;
    justify-content: space-around;
    gap: 4px;
  }

  .app-frame.is-mobile .nav-btn {
    flex: 1;
    justify-content: center;
    min-height: 46px;
    padding: 6px 4px;
    border-radius: 12px;
    position: relative;
    font-size: 11px;
  }

  .app-frame.is-mobile .nav-btn.active {
    border-left: none;
    border-top: none;
    background: rgba(var(--accent-rgb), 0.18);
    box-shadow: inset 0 0 0 1px rgba(var(--accent-rgb), 0.35);
  }

  .app-frame.is-mobile .nav-label {
    flex-direction: column;
    gap: 3px;
  }

  .app-frame.is-mobile .badge {
    position: absolute;
    top: 2px;
    right: 12%;
  }

  .app-frame.is-mobile .content {
    flex: 1;
    min-height: 0;
  }

  .mh-mode {
    display: inline-flex;
    align-items: center;
    padding: 2px;
    margin-left: 6px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.06);
    border: 1px solid rgba(255, 255, 255, 0.1);
  }

  .mh-mode button {
    height: 22px;
    padding: 0 9px;
    border-radius: 999px;
    font-size: 11px;
    font-weight: 600;
    color: var(--muted);
  }

  .mh-mode button.active {
    background: var(--accent);
    color: #fff;
  }

  /* ================= Google TV Sidebar & Frame ================= */
  .app-frame.is-tv-frame {
    border: none;
  }

  .app-frame.is-tv-frame .sidebar {
    width: 176px;
    padding: 18px 10px 18px 16px;
    gap: 12px;
    justify-content: flex-start;
  }

  .tv-brand {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 2px 4px 10px;
    border-bottom: 1px solid var(--border);
  }

  .tv-brand-icon {
    width: 24px;
    height: 24px;
    border-radius: 6px;
    box-shadow: 0 0 12px rgba(var(--accent-rgb), 0.45);
    flex-shrink: 0;
  }

  .tv-brand-meta {
    display: flex;
    flex-direction: column;
    line-height: 1.1;
  }

  .tv-brand-name {
    font-size: 16px;
    font-weight: 800;
    letter-spacing: 0.2px;
  }

  .tv-brand-tag {
    font-size: 10px;
    font-weight: 700;
    color: var(--accent-hover);
    text-transform: uppercase;
    letter-spacing: 0.5px;
  }

  .app-frame.is-tv-frame nav {
    gap: 5px;
    flex: 1;
  }

  .app-frame.is-tv-frame .nav-btn {
    min-height: 40px;
    padding: 8px 11px;
    font-size: 14.5px;
    font-weight: 600;
    border-radius: 10px;
  }

  .app-frame.is-tv-frame .nav-label {
    gap: 10px;
  }

  .app-frame.is-tv-frame .nav-label svg {
    width: 17px;
    height: 17px;
  }

  .app-frame.is-tv-frame .badge {
    font-size: 11px;
    padding: 1px 7px;
  }

  .tv-lang-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    min-height: 36px;
    padding: 6px 10px;
    border-radius: 9px;
    background: rgba(255, 255, 255, 0.06);
    border: 1px solid var(--border);
    font-size: 13px;
    font-weight: 700;
    color: var(--muted);
  }

  .tv-lang-btn .active {
    color: var(--accent-hover);
  }

  .tv-lang-btn .sep {
    opacity: 0.4;
  }

  .tv-exit-toast {
    position: fixed;
    left: 50%;
    bottom: 36px;
    transform: translateX(-50%);
    z-index: 95;
    padding: 12px 22px;
    border-radius: 999px;
    background: rgba(12, 14, 22, 0.94);
    border: 2px solid var(--accent);
    color: #fff;
    font-size: 15px;
    font-weight: 600;
    box-shadow: 0 12px 30px rgba(0, 0, 0, 0.65);
  }
</style>
