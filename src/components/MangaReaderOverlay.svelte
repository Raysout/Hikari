<script lang="ts">
  import { onDestroy, onMount, untrack } from "svelte";
  import { api, mangaImageUrl } from "../lib/api";
  import { syncDiscordReading } from "../lib/discord";
  import { getDict, pickAnimeTitle } from "../lib/i18n";
  import { isAndroidPlatform } from "../lib/player";
  import type {
    ChapterInfo,
    Lang,
    MangaDetails,
    MangaPage,
    MangaProviderSourceMatch,
    ReadingMode,
  } from "../lib/types";

  interface Props {
    details: MangaDetails;
    source: MangaProviderSourceMatch;
    chapters: ChapterInfo[];
    initialChapter: ChapterInfo;
    startPage: number;
    initialMode: ReadingMode;
    lang: Lang;
    titleLang: Lang;
    onClose: () => void;
  }

  let {
    details,
    source,
    chapters,
    initialChapter,
    startPage,
    initialMode,
    lang,
    titleLang,
    onClose,
  }: Props = $props();

  const t = $derived(getDict(lang));

  let chapter = $state<ChapterInfo>(untrack(() => initialChapter));
  let pages = $state<MangaPage[]>([]);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let currentPage = $state<number>(Math.max(0, untrack(() => startPage)));
  let readingMode = $state<ReadingMode>(untrack(() => initialMode));
  let fitMode = $state<"width" | "height" | "original">("width");
  let hudVisible = $state(true);
  let filtersOpen = $state(false);
  let zoom = $state(1);
  let brightness = $state(100);
  let warmTint = $state(false);
  let widePages = $state<Set<number>>(new Set());
  let webtoonEl = $state<HTMLDivElement | null>(null);

  let saveTimer: ReturnType<typeof setTimeout> | null = null;
  let pinchStartDist: number | null = null;
  let pinchStartZoom = 1;
  const prefetchedUrls = new Set<string>();

  const isOffline = $derived(pages.length > 0 && pages[0].url.startsWith("local://"));

  const chapterIndex = $derived(
    chapters.findIndex((c) => c.chapterRef === chapter.chapterRef),
  );
  const prevChapter = $derived(
    chapterIndex > 0 ? chapters[chapterIndex - 1] : null,
  );
  const nextChapter = $derived(
    chapterIndex >= 0 && chapterIndex + 1 < chapters.length
      ? chapters[chapterIndex + 1]
      : null,
  );

  // Compute pages to render in double-page mode (wide spread renders alone)
  const doublePair = $derived.by(() => {
    if (readingMode !== "double" || pages.length === 0) return [];
    const first = pages[currentPage];
    if (!first) return [];
    if (widePages.has(currentPage)) return [first];
    const second = pages[currentPage + 1];
    if (!second || widePages.has(currentPage + 1)) return [first];
    return [second, first]; // RTL manga spread: right page is first, left page is second
  });

  const stageFilter = $derived(
    `brightness(${brightness}%)${warmTint ? " sepia(18%)" : ""}`,
  );

  function loadDisplayPrefs() {
    try {
      const raw = localStorage.getItem("hikari.readerDisplay");
      if (!raw) return;
      const parsed = JSON.parse(raw) as { brightness?: number; warmTint?: boolean };
      if (typeof parsed.brightness === "number") {
        brightness = Math.min(100, Math.max(40, parsed.brightness));
      }
      if (typeof parsed.warmTint === "boolean") {
        warmTint = parsed.warmTint;
      }
    } catch {
      // ignore
    }
  }

  function saveDisplayPrefs() {
    try {
      localStorage.setItem(
        "hikari.readerDisplay",
        JSON.stringify({ brightness, warmTint }),
      );
    } catch {
      // ignore
    }
  }

  function pageSrc(p: MangaPage): string {
    return mangaImageUrl(p.url, source.providerId);
  }

  function onImageLoad(idx: number, e: Event) {
    const img = e.currentTarget as HTMLImageElement;
    if (img.naturalWidth > img.naturalHeight * 1.15 && !widePages.has(idx)) {
      const next = new Set(widePages);
      next.add(idx);
      widePages = next;
    }
  }

  function prefetchAround(idx: number) {
    for (let i = idx + 1; i <= Math.min(pages.length - 1, idx + 4); i++) {
      const url = pageSrc(pages[i]);
      if (!prefetchedUrls.has(url)) {
        prefetchedUrls.add(url);
        const img = new Image();
        img.src = url;
      }
    }
  }

  function persistProgress(immediate = false) {
    const save = () => {
      void api
        .saveReadingProgress({
          mangaKey: details.summary.mangaKey,
          lastChapter: chapter.chapter,
          lastVolume: chapter.volume,
          lastChapterRef: chapter.chapterRef,
          lastPage: currentPage,
          totalPages: pages.length,
          scrollPct: pages.length > 0 ? (currentPage + 1) / pages.length : 0,
          preferredProviderId: source.providerId,
          preferredGroup: chapter.scanlationGroup,
          preferredLang: chapter.language,
          readingMode,
          updatedAt: Math.floor(Date.now() / 1000),
        })
        .catch(() => {});
    };

    if (saveTimer) {
      clearTimeout(saveTimer);
      saveTimer = null;
    }
    if (immediate) {
      save();
    } else {
      saveTimer = setTimeout(save, 900);
    }
  }

  async function loadChapter(target: ChapterInfo, targetPage = 0) {
    chapter = target;
    loading = true;
    error = null;
    pages = [];
    widePages = new Set();
    currentPage = Math.max(0, targetPage);
    try {
      const loaded = await api.getMangaPages({
        providerId: source.providerId,
        chapterRef: target.chapterRef,
      });
      pages = loaded;
      currentPage = Math.min(Math.max(0, targetPage), Math.max(0, loaded.length - 1));
      prefetchAround(currentPage);
      persistProgress(true);
      if (readingMode === "webtoon" && webtoonEl) {
        requestAnimationFrame(() => {
          const el = webtoonEl?.querySelector(`[data-page-idx="${currentPage}"]`);
          el?.scrollIntoView({ behavior: "instant" as ScrollBehavior });
        });
      }
    } catch (e) {
      error = String(e);
    } finally {
      loading = false;
    }
  }

  function goToPage(idx: number) {
    if (pages.length === 0) return;
    if (idx < 0) {
      if (prevChapter) void loadChapter(prevChapter, 0);
      return;
    }
    if (idx >= pages.length) {
      if (nextChapter) void loadChapter(nextChapter, 0);
      return;
    }
    currentPage = idx;
    prefetchAround(idx);
    persistProgress(false);
    if (readingMode === "webtoon" && webtoonEl) {
      const el = webtoonEl.querySelector(`[data-page-idx="${idx}"]`);
      el?.scrollIntoView({ behavior: "smooth" });
    }
  }

  function stepNext() {
    const delta = readingMode === "double" ? Math.max(1, doublePair.length) : 1;
    goToPage(currentPage + delta);
  }

  function stepPrev() {
    const delta = readingMode === "double" ? 2 : 1;
    goToPage(Math.max(0, currentPage - delta));
  }

  function setZoom(next: number) {
    zoom = Math.round(Math.min(3, Math.max(0.5, next)) * 100) / 100;
  }

  function cycleFitMode() {
    if (fitMode === "width") fitMode = "height";
    else if (fitMode === "height") fitMode = "original";
    else fitMode = "width";
  }

  function handleWheel(e: WheelEvent) {
    if (!e.ctrlKey) return;
    e.preventDefault();
    const delta = e.deltaY < 0 ? 0.15 : -0.15;
    setZoom(zoom + delta);
  }

  function touchDistance(t1: Touch, t2: Touch): number {
    return Math.hypot(t2.clientX - t1.clientX, t2.clientY - t1.clientY);
  }

  function handleTouchStart(e: TouchEvent) {
    if (e.touches.length === 2) {
      pinchStartDist = touchDistance(e.touches[0], e.touches[1]);
      pinchStartZoom = zoom;
    }
  }

  function handleTouchMove(e: TouchEvent) {
    if (e.touches.length === 2 && pinchStartDist && pinchStartDist > 0) {
      e.preventDefault();
      const ratio = touchDistance(e.touches[0], e.touches[1]) / pinchStartDist;
      setZoom(pinchStartZoom * ratio);
    }
  }

  function handleTouchEnd() {
    pinchStartDist = null;
  }

  function handlePagedClick(e: MouseEvent) {
    const width = window.innerWidth || 1;
    const x = e.clientX / width;
    if (x < 0.3) {
      if (readingMode === "rtl" || readingMode === "double") stepNext();
      else stepPrev();
    } else if (x > 0.7) {
      if (readingMode === "rtl" || readingMode === "double") stepPrev();
      else stepNext();
    } else {
      hudVisible = !hudVisible;
      if (!hudVisible) filtersOpen = false;
    }
  }

  function handleKeyDown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      handleClose();
      return;
    }
    if (e.key === "+" || e.key === "=") {
      setZoom(zoom + 0.15);
      return;
    }
    if (e.key === "-") {
      setZoom(zoom - 0.15);
      return;
    }
    if (e.key === "0") {
      setZoom(1);
      return;
    }
    if (readingMode === "webtoon") {
      if (e.key === "ArrowRight" && nextChapter) void loadChapter(nextChapter, 0);
      if (e.key === "ArrowLeft" && prevChapter) void loadChapter(prevChapter, 0);
      return;
    }
    if (e.key === "ArrowRight" || e.key === " ") {
      e.preventDefault();
      if (readingMode === "rtl" || readingMode === "double") stepPrev();
      else stepNext();
    } else if (e.key === "ArrowLeft") {
      e.preventDefault();
      if (readingMode === "rtl" || readingMode === "double") stepNext();
      else stepPrev();
    }
  }

  function handleClose() {
    persistProgress(true);
    onClose();
  }

  function handleWebtoonScroll() {
    if (!webtoonEl || pages.length === 0) return;
    const imgs = webtoonEl.querySelectorAll<HTMLElement>("[data-page-idx]");
    const midY = window.innerHeight * 0.4;
    let bestIdx = currentPage;
    for (const el of imgs) {
      const rect = el.getBoundingClientRect();
      if (rect.top <= midY && rect.bottom >= 0) {
        bestIdx = Number(el.dataset.pageIdx ?? 0);
      }
    }
    if (bestIdx !== currentPage) {
      currentPage = bestIdx;
      prefetchAround(bestIdx);
      persistProgress(false);
    }
  }

  onMount(() => {
    loadDisplayPrefs();
    window.addEventListener("keydown", handleKeyDown);
    const onBack = () => handleClose();
    window.addEventListener("hikari-android-back", onBack);
    void loadChapter(initialChapter, startPage);
    return () => {
      window.removeEventListener("keydown", handleKeyDown);
      window.removeEventListener("hikari-android-back", onBack);
    };
  });

  $effect(() => {
    syncDiscordReading({
      manga: details.summary,
      titleLang,
      lang,
      chapterLabel: chapter.chapterLabel,
      pageIndex: currentPage,
      totalPages: pages.length,
      providerName: isOffline ? t.offlineTag : source.providerName,
    });
  });

  onDestroy(() => {
    if (saveTimer) clearTimeout(saveTimer);
  });
</script>

<div
  class="reader-root"
  role="application"
  onwheel={handleWheel}
  ontouchstart={handleTouchStart}
  ontouchmove={handleTouchMove}
  ontouchend={handleTouchEnd}
>
  {#if hudVisible}
    <header class="reader-top">
      <button class="hud-btn" onclick={handleClose}>{t.backBtn}</button>

      <div class="rt-title">
        <div class="rt-manga">
          {pickAnimeTitle(details.summary, titleLang)}
          {#if isOffline}
            <span class="offline-pill">{t.offlineTag}</span>
          {/if}
        </div>
        <div class="rt-ch">
          {#if chapter.volume}{t.volShort} {chapter.volume} · {/if}
          {t.chShort} {chapter.chapterLabel}
          {#if chapter.title} — {chapter.title}{/if}
        </div>
      </div>

      <div class="rt-controls">
        <select
          class="hud-select"
          value={readingMode}
          onchange={(e) => {
            readingMode = (e.currentTarget as HTMLSelectElement).value as ReadingMode;
            persistProgress(true);
          }}
        >
          <option value="webtoon">{t.readingModeWebtoon}</option>
          <option value="rtl">{t.readingModeRtl}</option>
          <option value="ltr">{t.readingModeLtr}</option>
          {#if !isAndroidPlatform}
            <option value="double">{t.readingModeDouble}</option>
          {/if}
        </select>

        {#if readingMode !== "webtoon"}
          <button class="hud-btn" onclick={cycleFitMode}>
            {fitMode === "width" ? t.fitWidth : fitMode === "height" ? t.fitHeight : t.fitOriginal}
          </button>
        {/if}

        <div class="zoom-group">
          <button class="hud-btn sm" onclick={() => setZoom(zoom - 0.15)}>−</button>
          <button class="hud-btn sm" onclick={() => setZoom(1)} title={t.zoomReset}>
            {Math.round(zoom * 100)}%
          </button>
          <button class="hud-btn sm" onclick={() => setZoom(zoom + 0.15)}>+</button>
        </div>

        <button
          class="hud-btn {filtersOpen ? 'active' : ''}"
          onclick={() => (filtersOpen = !filtersOpen)}
        >
          ☀ {t.readerFiltersBtn}
        </button>
      </div>
    </header>

    {#if filtersOpen}
      <div class="filters-popover">
        <label class="fp-row">
          <span>{t.brightnessLabel}: {brightness}%</span>
          <input
            type="range"
            min="40"
            max="100"
            step="5"
            bind:value={brightness}
            oninput={saveDisplayPrefs}
          />
        </label>
        <label class="fp-check">
          <input type="checkbox" bind:checked={warmTint} onchange={saveDisplayPrefs} />
          <span>{t.warmTintLabel}</span>
        </label>
      </div>
    {/if}
  {/if}

  <div class="reader-stage" style="filter: {stageFilter};">
    {#if loading}
      <div class="stage-msg">{t.loadingPages}</div>
    {:else if error}
      <div class="stage-msg err">{t.loadError}: {error}</div>
    {:else if pages.length === 0}
      <div class="stage-msg">{t.noChaptersFound}</div>
    {:else if readingMode === "webtoon"}
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        class="webtoon-scroll"
        bind:this={webtoonEl}
        onscroll={handleWebtoonScroll}
        onclick={() => {
          hudVisible = !hudVisible;
          if (!hudVisible) filtersOpen = false;
        }}
      >
        {#each pages as p (p.index)}
          <div
            class="wt-page"
            data-page-idx={p.index}
            style="width: min({Math.round(860 * zoom)}px, {zoom > 1 ? `${Math.round(zoom * 100)}%` : '100%'});"
          >
            <img src={pageSrc(p)} alt="Page {p.index + 1}" loading="lazy" decoding="async" />
          </div>
        {/each}

        <div class="chapter-end">
          <div class="ce-label">{t.chapterFinished} ({t.chShort} {chapter.chapterLabel})</div>
          <div class="ce-actions">
            {#if prevChapter}
              <button class="hud-btn" onclick={(e) => { e.stopPropagation(); void loadChapter(prevChapter, 0); }}>
                {t.prevChapter}
              </button>
            {/if}
            {#if nextChapter}
              <button class="primary-btn" onclick={(e) => { e.stopPropagation(); void loadChapter(nextChapter, 0); }}>
                {t.nextChapter}
              </button>
            {/if}
          </div>
        </div>
      </div>
    {:else if readingMode === "double"}
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="double-stage" onclick={handlePagedClick}>
        <div class="double-inner" style="transform: scale({zoom});">
          {#each doublePair as p (p.index)}
            <img
              src={pageSrc(p)}
              alt="Page {p.index + 1}"
              decoding="async"
              onload={(e) => onImageLoad(p.index, e)}
            />
          {/each}
        </div>
      </div>
    {:else}
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="paged-stage fit-{fitMode}" onclick={handlePagedClick}>
        {#if pages[currentPage]}
          <img
            src={pageSrc(pages[currentPage])}
            alt="Page {currentPage + 1}"
            decoding="async"
            style="transform: scale({zoom});"
            onload={(e) => onImageLoad(currentPage, e)}
          />
        {/if}
      </div>
    {/if}
  </div>

  {#if hudVisible && pages.length > 0}
    <footer class="reader-bottom">
      <button
        class="hud-btn"
        disabled={!prevChapter}
        onclick={() => prevChapter && void loadChapter(prevChapter, 0)}
      >
        {t.prevChapter}
      </button>

      <div class="scrubber">
        <span class="page-counter">
          {t.pageOf} {currentPage + 1} / {pages.length}
        </span>
        <input
          type="range"
          min="0"
          max={Math.max(0, pages.length - 1)}
          value={currentPage}
          oninput={(e) => goToPage(Number((e.currentTarget as HTMLInputElement).value))}
        />
      </div>

      <button
        class="hud-btn"
        disabled={!nextChapter}
        onclick={() => nextChapter && void loadChapter(nextChapter, 0)}
      >
        {t.nextChapter}
      </button>
    </footer>
  {/if}
</div>

<style>
  .reader-root {
    position: fixed;
    inset: 0;
    z-index: 100;
    background: #090b10;
    color: #fff;
    display: flex;
    flex-direction: column;
  }

  .reader-top,
  .reader-bottom {
    position: fixed;
    left: 0;
    right: 0;
    z-index: 10;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 10px 16px;
    background: rgba(11, 13, 21, 0.92);
    backdrop-filter: blur(10px);
  }

  .reader-top {
    top: 0;
    border-bottom: 1px solid rgba(255, 255, 255, 0.08);
  }

  .reader-bottom {
    bottom: 0;
    border-top: 1px solid rgba(255, 255, 255, 0.08);
  }

  .rt-title {
    flex: 1;
    min-width: 0;
    text-align: center;
  }

  .rt-manga {
    font-size: 13.5px;
    font-weight: 700;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    max-width: 100%;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .offline-pill {
    padding: 1px 6px;
    border-radius: 5px;
    font-size: 10px;
    font-weight: 700;
    background: rgba(52, 211, 153, 0.22);
    color: #34d399;
  }

  .rt-ch {
    font-size: 11.5px;
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .rt-controls {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  .zoom-group {
    display: inline-flex;
    gap: 3px;
  }

  .hud-btn,
  .hud-select {
    height: 32px;
    padding: 0 10px;
    border-radius: 8px;
    background: rgba(255, 255, 255, 0.08);
    border: 1px solid rgba(255, 255, 255, 0.12);
    color: #fff;
    font-size: 12px;
    font-weight: 600;
  }

  .hud-btn.sm {
    padding: 0 8px;
  }

  .hud-btn.active {
    border-color: rgba(var(--accent-rgb), 0.7);
    background: rgba(var(--accent-rgb), 0.22);
  }

  .hud-btn:disabled {
    opacity: 0.35;
    cursor: not-allowed;
  }

  .hud-select option {
    background: #141726;
    color: #fff;
  }

  .filters-popover {
    position: fixed;
    top: 58px;
    right: 16px;
    z-index: 15;
    width: 240px;
    padding: 14px;
    border-radius: 12px;
    background: rgba(17, 20, 32, 0.96);
    border: 1px solid rgba(255, 255, 255, 0.12);
    display: flex;
    flex-direction: column;
    gap: 12px;
    font-size: 12.5px;
  }

  .fp-row {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .fp-row input[type="range"] {
    accent-color: var(--accent);
  }

  .fp-check {
    display: flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
  }

  .primary-btn {
    height: 36px;
    padding: 0 16px;
    border-radius: 9px;
    background: var(--accent);
    color: #fff;
    font-weight: 600;
    font-size: 13px;
  }

  .reader-stage {
    flex: 1;
    min-height: 0;
    display: flex;
    justify-content: center;
    align-items: center;
    overflow: hidden;
    transition: filter 0.15s ease;
  }

  .stage-msg {
    font-size: 14px;
    color: var(--muted);
  }

  .stage-msg.err {
    color: #fb7185;
  }

  .webtoon-scroll {
    width: 100%;
    height: 100%;
    overflow-y: auto;
    overflow-x: auto;
    -webkit-overflow-scrolling: touch;
    overscroll-behavior: contain;
    display: block;
    padding: 58px 0 80px;
  }

  .wt-page {
    margin: 0 auto;
    flex-shrink: 0;
  }

  .wt-page img {
    width: 100%;
    height: auto;
    display: block;
    user-select: none;
  }

  .chapter-end {
    margin: 32px auto 48px;
    width: fit-content;
    max-width: calc(100% - 32px);
    padding: 20px 24px;
    border-radius: 14px;
    background: rgba(255, 255, 255, 0.05);
    border: 1px solid rgba(255, 255, 255, 0.1);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 12px;
  }

  .ce-label {
    font-size: 14px;
    font-weight: 600;
  }

  .ce-actions {
    display: flex;
    gap: 10px;
  }

  .paged-stage,
  .double-stage {
    width: 100%;
    height: 100%;
    display: flex;
    justify-content: center;
    align-items: center;
    overflow: auto;
    cursor: pointer;
    user-select: none;
  }

  .paged-stage img,
  .double-inner {
    transform-origin: center center;
    transition: transform 0.12s ease;
  }

  .paged-stage.fit-height img {
    max-height: 100%;
    max-width: 100%;
    object-fit: contain;
  }

  .paged-stage.fit-width img {
    width: min(920px, 100%);
    height: auto;
    max-height: none;
    margin: auto;
  }

  .paged-stage.fit-original img {
    width: auto;
    height: auto;
    max-width: none;
    max-height: none;
    margin: auto;
  }

  .double-inner {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 4px;
    max-width: 100%;
    max-height: 100%;
  }

  .double-inner img {
    max-height: 96vh;
    max-width: 49vw;
    object-fit: contain;
  }

  .scrubber {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 10px;
    max-width: 480px;
  }

  .scrubber input[type="range"] {
    flex: 1;
    accent-color: var(--accent);
  }

  .page-counter {
    font-size: 12px;
    font-weight: 600;
    white-space: nowrap;
    color: rgba(255, 255, 255, 0.85);
  }

  @media (max-width: 640px) {
    .reader-top,
    .reader-bottom {
      padding: 8px 10px;
      gap: 6px;
    }
    .rt-title,
    .zoom-group {
      display: none;
    }
  }
</style>
