<script lang="ts">
  import { onMount } from "svelte";
  import { api, mangaImageUrl } from "../lib/api";
  import { getDict, pickAnimeTitle, pickSecondaryTitle } from "../lib/i18n";
  import type {
    ChapterInfo,
    Lang,
    MangaDetails,
    MangaProviderSourceMatch,
    MangaSummary,
    ReadingMode,
    ReadingProgress,
  } from "../lib/types";

  interface Props {
    manga: MangaSummary;
    lang: Lang;
    titleLang: Lang;
    onClose: () => void;
    onRead: (ctx: {
      details: MangaDetails;
      source: MangaProviderSourceMatch;
      chapters: ChapterInfo[];
      chapter: ChapterInfo;
      startPage: number;
      readingMode: ReadingMode;
    }) => void;
    onDownloadQueued?: () => void;
  }

  let { manga, lang, titleLang, onClose, onRead, onDownloadQueued }: Props = $props();
  const t = $derived(getDict(lang));

  let loading = $state(true);
  let error = $state<string | null>(null);
  let details = $state<MangaDetails | null>(null);
  let progress = $state<ReadingProgress | null>(null);
  let isFavorite = $state(false);
  let selectedProviderId = $state<string>("");
  let langFilter = $state<"all" | "ru" | "en">("all");
  let newestFirst = $state(true);
  let downloadedRefs = $state<Set<string>>(new Set());
  let queueingRefs = $state<Set<string>>(new Set());
  let dlToast = $state<string | null>(null);

  const activeSource = $derived.by(() => {
    if (!details || details.sources.length === 0) return null;
    return (
      details.sources.find((s) => s.providerId === selectedProviderId) ??
      details.sources[0]
    );
  });

  const filteredChapters = $derived.by(() => {
    const raw = activeSource?.chapters ?? [];
    const byLang =
      langFilter === "all"
        ? raw
        : raw.filter((c) => c.language.toLowerCase() === langFilter);
    const list = [...byLang];
    list.sort((a, b) =>
      newestFirst ? b.chapter - a.chapter : a.chapter - b.chapter,
    );
    return list;
  });

  // Always ascending list for the reader's prev/next navigation
  const readerChapters = $derived.by(() => {
    const raw = activeSource?.chapters ?? [];
    const byLang =
      langFilter === "all"
        ? raw
        : raw.filter((c) => c.language.toLowerCase() === langFilter);
    return [...byLang].sort((a, b) => a.chapter - b.chapter);
  });

  function defaultReadingMode(): ReadingMode {
    if (progress?.readingMode) return progress.readingMode;
    const kind = (manga.kind ?? "").toLowerCase();
    if (kind === "manhwa" || kind === "manhua") return "webtoon";
    return "webtoon";
  }

  function coverUrl(): string {
    const prov = manga.sourceHint?.split(":")[0] ?? "mangadex";
    return mangaImageUrl(manga.posterUrl, prov);
  }

  function openChapter(ch: ChapterInfo, startPage = 0) {
    if (!details || !activeSource) return;
    const list = readerChapters.length > 0 ? readerChapters : activeSource.chapters;
    onRead({
      details,
      source: activeSource,
      chapters: list,
      chapter: ch,
      startPage,
      readingMode: defaultReadingMode(),
    });
  }

  function handlePrimaryRead() {
    if (!details || !activeSource || readerChapters.length === 0) return;
    if (progress) {
      const match =
        readerChapters.find((c) => c.chapterRef === progress?.lastChapterRef) ??
        readerChapters.find((c) => Math.abs(c.chapter - (progress?.lastChapter ?? 0)) < 0.001) ??
        readerChapters[0];
      openChapter(match, Math.max(0, progress.lastPage));
    } else {
      openChapter(readerChapters[0], 0);
    }
  }

  async function toggleFavorite() {
    if (isFavorite) {
      await api.removeMangaFavorite(manga.mangaKey).catch(() => {});
      isFavorite = false;
    } else {
      const readCh = Math.floor(progress?.lastChapter ?? 0);
      await api
        .setMangaFavorite({
          mangaKey: manga.mangaKey,
          listStatus: "reading",
          readChapters: readCh,
        })
        .catch(() => {});
      if (details?.summary.shikimoriId) {
        void api
          .syncShikiMangaRate({
            shikimoriId: details.summary.shikimoriId,
            status: "watching",
            chapters: readCh,
          })
          .catch(() => {});
      }
      isFavorite = true;
    }
  }

  async function downloadChapter(ch: ChapterInfo) {
    if (!activeSource || queueingRefs.has(ch.chapterRef)) return;
    const nextQ = new Set(queueingRefs);
    nextQ.add(ch.chapterRef);
    queueingRefs = nextQ;
    try {
      await api.startMangaDownload({
        mangaKey: manga.mangaKey,
        mangaTitle: pickAnimeTitle(manga, titleLang),
        providerId: activeSource.providerId,
        chapterRef: ch.chapterRef,
        chapterNum: ch.chapter,
        chapterLabel: ch.chapterLabel,
        chapterTitle: ch.title,
        language: ch.language,
      });
      dlToast = `${t.chShort} ${ch.chapterLabel} ${t.queuedPrefix}`;
      setTimeout(() => (dlToast = null), 2200);
      onDownloadQueued?.();
    } catch (e) {
      dlToast = `${t.downloadErr}: ${String(e)}`;
      setTimeout(() => (dlToast = null), 3000);
    } finally {
      const cleaned = new Set(queueingRefs);
      cleaned.delete(ch.chapterRef);
      queueingRefs = cleaned;
    }
  }

  async function downloadBatch() {
    const targets = readerChapters
      .filter((c) => !downloadedRefs.has(c.chapterRef))
      .slice(0, 10);
    for (const ch of targets) {
      await downloadChapter(ch);
    }
  }

  onMount(async () => {
    loading = true;
    error = null;
    try {
      const [det, prog, favs, dls] = await Promise.all([
        api.getMangaDetails(manga),
        api.getReadingProgress(manga.mangaKey).catch(() => null),
        api.listMangaFavorites().catch(() => []),
        api.listMangaDownloads().catch(() => []),
      ]);
      details = det;
      progress = prog;
      isFavorite = favs.some((f) => f.mangaKey === manga.mangaKey);
      downloadedRefs = new Set(
        dls.filter((d) => d.status === "completed").map((d) => d.chapterRef),
      );
      if (det.sources.length > 0) {
        selectedProviderId = prog?.preferredProviderId ?? det.sources[0].providerId;
        const firstSrc = det.sources.find((s) => s.providerId === selectedProviderId) ?? det.sources[0];
        if (prog?.preferredLang === "ru" || prog?.preferredLang === "en") {
          langFilter = prog.preferredLang;
        } else if (lang === "ru" && firstSrc.chapters.some((c) => c.language === "ru")) {
          langFilter = "ru";
        }
      }
    } catch (e) {
      error = String(e);
    } finally {
      loading = false;
    }
  });
</script>

<div class="modal-backdrop" role="dialog" aria-modal="true">
  <button class="backdrop-click" onclick={onClose} aria-label={t.close}></button>
  <div class="modal-card">
    <button class="close-btn" onclick={onClose} title={t.close}>✕</button>

    <div class="hero">
      <div class="cover">
        {#if manga.posterUrl}
          <img src={coverUrl()} alt={pickAnimeTitle(manga, titleLang)} />
        {:else}
          <div class="no-poster">{t.noPoster}</div>
        {/if}
      </div>

      <div class="info">
        <h2>{pickAnimeTitle(manga, titleLang)}</h2>
        {#if pickSecondaryTitle(manga, titleLang)}
          <div class="sub-title">{pickSecondaryTitle(manga, titleLang)}</div>
        {/if}

        <div class="chips">
          {#if manga.kind}<span class="chip">{manga.kind}</span>{/if}
          {#if manga.status}<span class="chip">{manga.status}</span>{/if}
          {#if manga.year}<span class="chip">{manga.year}</span>{/if}
          {#each manga.genres.slice(0, 5) as g (g)}
            <span class="chip muted">{g}</span>
          {/each}
        </div>

        {#if details?.synopsis}
          <p class="synopsis">{details.synopsis}</p>
        {/if}

        <div class="actions">
          <button
            class="primary-btn"
            disabled={loading || readerChapters.length === 0}
            onclick={handlePrimaryRead}
          >
            {#if progress}
              {t.resumeChapter} {progress.lastChapter})
            {:else}
              {t.readFromFirst}
            {/if}
          </button>

          <button class="secondary-btn {isFavorite ? 'fav-active' : ''}" onclick={toggleFavorite}>
            {isFavorite ? t.inFavorites : t.addToFavorites}
          </button>
        </div>
      </div>
    </div>

    <div class="chapters-area">
      {#if loading}
        <div class="status-msg">{t.searchingChapters}</div>
      {:else if error}
        <div class="status-msg err">{t.loadError}: {error}</div>
      {:else if !activeSource || activeSource.chapters.length === 0}
        <div class="status-msg">{t.noChaptersFound}</div>
      {:else}
        <div class="chapters-toolbar">
          <div class="ct-left">
            <h3>{t.chaptersHeader} ({filteredChapters.length})</h3>
            {#if details && details.sources.length > 1}
              <select bind:value={selectedProviderId}>
                {#each details.sources as src (src.providerId)}
                  <option value={src.providerId}>{src.providerName}</option>
                {/each}
              </select>
            {/if}
          </div>

          <div class="ct-right">
            <div class="lang-pills">
              <button class="pill {langFilter === 'all' ? 'active' : ''}" onclick={() => (langFilter = 'all')}>
                {t.langFilterAll}
              </button>
              <button class="pill {langFilter === 'ru' ? 'active' : ''}" onclick={() => (langFilter = 'ru')}>
                RU
              </button>
              <button class="pill {langFilter === 'en' ? 'active' : ''}" onclick={() => (langFilter = 'en')}>
                EN
              </button>
            </div>

            <button class="sort-btn" onclick={() => (newestFirst = !newestFirst)}>
              {newestFirst ? t.sortNewest : t.sortOldest}
            </button>

            <button class="sort-btn" onclick={downloadBatch} disabled={readerChapters.length === 0}>
              {t.downloadChaptersBatch}
            </button>
          </div>
        </div>

        {#if dlToast}
          <div class="dl-toast">{dlToast}</div>
        {/if}

        <div class="chapter-list">
          {#each filteredChapters as ch (ch.id)}
            {@const isCurrent = progress?.lastChapterRef === ch.chapterRef}
            {@const isDownloaded = downloadedRefs.has(ch.chapterRef)}
            <div class="chapter-row {isCurrent ? 'current' : ''}">
              <button
                class="ch-click"
                onclick={() => openChapter(ch, isCurrent ? progress?.lastPage ?? 0 : 0)}
              >
                <div class="ch-main">
                  <span class="ch-num">
                    {#if ch.volume}{t.volShort} {ch.volume} · {/if}{t.chShort} {ch.chapterLabel}
                  </span>
                  {#if ch.title}
                    <span class="ch-title">{ch.title}</span>
                  {/if}
                </div>
                <div class="ch-meta">
                  {#if ch.scanlationGroup}
                    <span class="ch-group">{ch.scanlationGroup}</span>
                  {/if}
                  <span class="ch-lang">{ch.language.toUpperCase()}</span>
                  {#if isCurrent}
                    <span class="ch-cur">{t.currentTag}</span>
                  {/if}
                </div>
              </button>
              <button
                class="ch-dl-btn {isDownloaded ? 'done' : ''}"
                disabled={queueingRefs.has(ch.chapterRef)}
                onclick={() => downloadChapter(ch)}
                title={t.downloadChapterTitle}
              >
                {isDownloaded ? "✓" : queueingRefs.has(ch.chapterRef) ? "…" : "⬇"}
              </button>
            </div>
          {/each}
        </div>
      {/if}
    </div>
  </div>
</div>

<style>
  .modal-backdrop {
    position: fixed;
    inset: 0;
    z-index: 80;
    background: rgba(6, 8, 14, 0.78);
    backdrop-filter: blur(8px);
    display: grid;
    place-items: center;
    padding: 20px;
  }

  .backdrop-click {
    position: fixed;
    inset: 0;
    cursor: default;
  }

  .modal-card {
    position: relative;
    z-index: 1;
    width: min(860px, 100%);
    max-height: 88vh;
    overflow-y: auto;
    border-radius: 16px;
    background: #131624;
    border: 1px solid var(--border);
    padding: 22px;
    display: flex;
    flex-direction: column;
    gap: 18px;
  }

  .close-btn {
    position: absolute;
    top: 14px;
    right: 14px;
    width: 32px;
    height: 32px;
    border-radius: 8px;
    background: rgba(255, 255, 255, 0.06);
    color: var(--muted);
  }

  .close-btn:hover {
    color: #fff;
    background: rgba(255, 255, 255, 0.12);
  }

  .hero {
    display: flex;
    gap: 18px;
  }

  .cover {
    width: 168px;
    flex-shrink: 0;
    aspect-ratio: 2 / 3;
    border-radius: 12px;
    overflow: hidden;
    background: var(--surface);
    border: 1px solid var(--border);
  }

  .cover img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .no-poster {
    width: 100%;
    height: 100%;
    display: grid;
    place-items: center;
    color: var(--muted);
    font-size: 12px;
  }

  .info {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding-right: 28px;
  }

  .info h2 {
    margin: 0;
    font-size: 20px;
    line-height: 1.25;
  }

  .sub-title {
    font-size: 13px;
    color: var(--muted);
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .chip {
    padding: 3px 9px;
    border-radius: 999px;
    font-size: 11.5px;
    font-weight: 600;
    background: rgba(var(--accent-rgb), 0.16);
    color: var(--accent-hover);
    text-transform: capitalize;
  }

  .chip.muted {
    background: rgba(255, 255, 255, 0.06);
    color: var(--muted);
  }

  .synopsis {
    margin: 0;
    font-size: 13px;
    line-height: 1.5;
    color: rgba(255, 255, 255, 0.8);
    max-height: 120px;
    overflow-y: auto;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    margin-top: auto;
  }

  .primary-btn {
    padding: 9px 16px;
    border-radius: 10px;
    background: var(--accent);
    color: #fff;
    font-weight: 600;
    font-size: 13px;
  }

  .primary-btn:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }

  .secondary-btn {
    padding: 9px 14px;
    border-radius: 10px;
    background: rgba(255, 255, 255, 0.06);
    border: 1px solid var(--border);
    color: var(--text);
    font-size: 13px;
    font-weight: 600;
  }

  .secondary-btn.fav-active {
    border-color: rgba(251, 113, 133, 0.55);
    color: #fb7185;
  }

  .chapters-area {
    border-top: 1px solid var(--border);
    padding-top: 14px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .chapters-toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }

  .ct-left,
  .ct-right {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .ct-left h3 {
    margin: 0;
    font-size: 15px;
  }

  .lang-pills {
    display: flex;
    gap: 4px;
  }

  .pill,
  .sort-btn {
    padding: 5px 10px;
    border-radius: 8px;
    font-size: 12px;
    font-weight: 600;
    background: rgba(255, 255, 255, 0.05);
    border: 1px solid var(--border);
    color: var(--muted);
  }

  .pill.active {
    background: rgba(var(--accent-rgb), 0.22);
    border-color: rgba(var(--accent-rgb), 0.6);
    color: #fff;
  }

  .chapter-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-height: 360px;
    overflow-y: auto;
  }

  .chapter-row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 8px 4px 12px;
    border-radius: 10px;
    background: rgba(255, 255, 255, 0.03);
    border: 1px solid rgba(255, 255, 255, 0.06);
    transition: background 0.12s, border-color 0.12s;
  }

  .ch-click {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 6px 0;
    text-align: left;
  }

  .ch-dl-btn {
    width: 30px;
    height: 30px;
    border-radius: 7px;
    background: rgba(255, 255, 255, 0.06);
    color: var(--muted);
    display: grid;
    place-items: center;
    flex-shrink: 0;
    font-size: 13px;
  }

  .ch-dl-btn:hover {
    background: rgba(var(--accent-rgb), 0.22);
    color: #fff;
  }

  .ch-dl-btn.done {
    color: #34d399;
  }

  .dl-toast {
    padding: 7px 12px;
    border-radius: 8px;
    background: rgba(var(--accent-rgb), 0.18);
    border: 1px solid rgba(var(--accent-rgb), 0.45);
    font-size: 12px;
  }

  .chapter-row:hover {
    background: rgba(255, 255, 255, 0.07);
    border-color: rgba(var(--accent-rgb), 0.45);
  }

  .chapter-row.current {
    border-color: rgba(var(--accent-rgb), 0.7);
    background: rgba(var(--accent-rgb), 0.12);
  }

  .ch-main {
    display: flex;
    align-items: baseline;
    gap: 8px;
    min-width: 0;
    flex: 1;
  }

  .ch-num {
    font-weight: 700;
    font-size: 13px;
    white-space: nowrap;
  }

  .ch-title {
    font-size: 12.5px;
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .ch-meta {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }

  .ch-group {
    font-size: 11.5px;
    color: var(--muted);
    max-width: 160px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .ch-lang {
    padding: 2px 6px;
    border-radius: 5px;
    font-size: 10.5px;
    font-weight: 700;
    background: rgba(255, 255, 255, 0.08);
  }

  .ch-cur {
    padding: 2px 6px;
    border-radius: 5px;
    font-size: 10.5px;
    font-weight: 700;
    background: var(--accent);
    color: #fff;
  }

  .status-msg {
    padding: 22px;
    text-align: center;
    color: var(--muted);
    font-size: 13px;
  }

  .status-msg.err {
    color: #fb7185;
  }

  @media (max-width: 640px) {
    .modal-backdrop {
      padding: 8px;
    }
    .hero {
      flex-direction: column;
      align-items: center;
      text-align: center;
    }
    .info {
      padding-right: 0;
      align-items: center;
    }
    .chips,
    .actions {
      justify-content: center;
    }
    .ch-group {
      display: none;
    }
  }
</style>
