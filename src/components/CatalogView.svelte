<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { formatClock, getDict, pickAnimeTitle, pickSecondaryTitle } from "../lib/i18n";
  import { isAndroidPlatform, startVoiceSearch } from "../lib/player";
  import type { AnimeSummary, HistoryEntry, Lang } from "../lib/types";

  interface Props {
    items: AnimeSummary[];
    history: HistoryEntry[];
    favoriteKeys: Set<string>;
    lang: Lang;
    titleLang: Lang;
    tvMode?: boolean;
    loading: boolean;
    loadingMore: boolean;
    hasMore: boolean;
    error: string | null;
    query: string;
    order: string;
    sourceMode: "shikimori" | "providers";
    onSearch: (q: string, order: string, page: number, mode: "shikimori" | "providers") => void;
    onLoadMore: () => void;
    onSelect: (anime: AnimeSummary) => void;
    onToggleFavorite: (anime: AnimeSummary) => void;
  }

  let {
    items,
    history,
    favoriteKeys,
    lang,
    titleLang,
    tvMode = false,
    loading,
    loadingMore,
    hasMore,
    error,
    query = $bindable(),
    order = $bindable(),
    sourceMode = $bindable(),
    onSearch,
    onLoadMore,
    onSelect,
    onToggleFavorite,
  }: Props = $props();

  const t = $derived(getDict(lang));

  let wrapEl: HTMLDivElement | undefined = $state();
  let sentinelEl: HTMLDivElement | undefined = $state();
  let observer: IntersectionObserver | null = null;
  let showTopBtn = $state(false);
  let heroIdx = $state(0);
  let heroPaused = $state(false);
  let heroTimer: number | null = null;
  let quickFilter = $state<string>("all");
  let voiceListening = $state(false);
  let voiceError = $state<string | null>(null);
  let voiceErrorTimer: number | null = null;
  let heroTouchX = 0;
  let heroTouchY = 0;

  const historyMap = $derived(new Map(history.map((h) => [h.progress.animeKey, h.progress])));

  const featured = $derived(
    items.filter((a) => Boolean(a.posterUrl)).slice(0, 5),
  );
  const currentHero = $derived(featured[heroIdx % Math.max(1, featured.length)] ?? null);

  function rawSource(a: AnimeSummary): string {
    return (a.sourceHint ?? a.animeKey).split(":")[0].toLowerCase();
  }

  const filterChips = $derived.by(() => {
    if (sourceMode === "shikimori") {
      return [
        { id: "all", label: t.filterAll },
        { id: "top", label: t.filterTopRated },
        { id: "series", label: t.filterSeries },
        { id: "movie", label: t.filterMovies },
      ];
    }

    return [
      { id: "all", label: t.filterAll },
      { id: "anilibria", label: "AniLibria" },
      { id: "yummyanime", label: "YummyAnime" },
      { id: "animelib", label: "AnimeLib" },
      { id: "top", label: t.filterTopRated },
      { id: "series", label: t.filterSeries },
      { id: "movie", label: t.filterMovies },
    ];
  });

  const filteredItems = $derived.by(() => {
    switch (quickFilter) {
      case "anilibria":
      case "yummyanime":
      case "animelib":
        return items.filter((a) => rawSource(a) === quickFilter);
      case "top":
        return items.filter((a) => (a.score ?? 0) >= 8.0);
      case "movie":
        return items.filter((a) => (a.kind ?? "").toLowerCase().includes("movie"));
      case "series":
        return items.filter((a) => !(a.kind ?? "").toLowerCase().includes("movie"));
      default:
        return items;
    }
  });

  $effect(() => {
    if (quickFilter !== "all" && !filterChips.some((c) => c.id === quickFilter)) {
      quickFilter = "all";
    }
  });

  function sourceLabel(a: AnimeSummary): string {
    const raw = (a.sourceHint ?? a.animeKey).split(":")[0];
    switch (raw) {
      case "anilibria":
        return "AniLibria";
      case "yummyanime":
        return "YummyAnime";
      case "animelib":
        return "AnimeLib";
      case "animevost":
        return "AnimeVost";
      case "animego":
        return "AnimeGO";
      case "kodik":
        return "Kodik";
      case "shiki":
      case "shikimori":
        return "Shikimori";
      default:
        return raw;
    }
  }

  function submitSearch(e: Event) {
    e.preventDefault();
    onSearch(query, order, 1, sourceMode);
  }

  async function triggerVoiceSearch() {
    if (voiceListening) return;
    voiceListening = true;
    voiceError = null;
    try {
      const res = await startVoiceSearch(lang, t.voicePrompt);
      if (!res.cancelled && res.text.trim()) {
        query = res.text.trim();
        onSearch(query, order, 1, sourceMode);
      }
    } catch {
      voiceError = t.voiceUnavailable;
      if (voiceErrorTimer) window.clearTimeout(voiceErrorTimer);
      voiceErrorTimer = window.setTimeout(() => {
        voiceError = null;
      }, 3200);
    } finally {
      voiceListening = false;
    }
  }

  function handleScroll() {
    if (!wrapEl) return;
    showTopBtn = wrapEl.scrollTop > 260;
    if (loading || loadingMore || !hasMore) return;
    const distanceToBottom = wrapEl.scrollHeight - wrapEl.scrollTop - wrapEl.clientHeight;
    if (distanceToBottom < 360) {
      onLoadMore();
    }
  }

  function scrollToTop() {
    wrapEl?.scrollTo({ top: 0, behavior: "smooth" });
  }

  function scrollToBottom() {
    if (!wrapEl) return;
    wrapEl.scrollTo({ top: wrapEl.scrollHeight, behavior: "smooth" });
  }

  $effect(() => {
    observer?.disconnect();
    if (!wrapEl || !sentinelEl) return;

    observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting) && !loading && !loadingMore && hasMore) {
          onLoadMore();
        }
      },
      {
        root: wrapEl,
        rootMargin: "320px 0px",
        threshold: 0.01,
      },
    );
    observer.observe(sentinelEl);

    return () => {
      observer?.disconnect();
    };
  });

  function startHeroTimer() {
    if (heroTimer) window.clearInterval(heroTimer);
    heroTimer = window.setInterval(() => {
      if (!heroPaused && featured.length > 1 && !query.trim()) {
        heroIdx = (heroIdx + 1) % featured.length;
      }
    }, 30_000);
  }

  function selectHero(idx: number) {
    const count = Math.max(1, featured.length);
    heroIdx = ((idx % count) + count) % count;
    startHeroTimer();
  }

  function handleHeroTouchStart(e: TouchEvent) {
    if (e.touches.length !== 1) return;
    heroTouchX = e.touches[0].clientX;
    heroTouchY = e.touches[0].clientY;
    heroPaused = true;
  }

  function handleHeroTouchEnd(e: TouchEvent) {
    heroPaused = false;
    if (featured.length <= 1 || e.changedTouches.length === 0) return;
    const dx = e.changedTouches[0].clientX - heroTouchX;
    const dy = e.changedTouches[0].clientY - heroTouchY;
    if (Math.abs(dx) > 42 && Math.abs(dx) > Math.abs(dy) * 1.2) {
      selectHero(heroIdx + (dx < 0 ? 1 : -1));
    }
  }

  onMount(() => {
    startHeroTimer();
    window.addEventListener("hikari-voice-search", triggerVoiceSearch);
  });

  onDestroy(() => {
    observer?.disconnect();
    window.removeEventListener("hikari-voice-search", triggerVoiceSearch);
    if (heroTimer) window.clearInterval(heroTimer);
    if (voiceErrorTimer) window.clearTimeout(voiceErrorTimer);
  });
</script>

<div class="catalog-wrap" bind:this={wrapEl} onscroll={handleScroll}>
  {#if !query.trim() && history.length > 0}
    <section class="section">
      <div class="sec-head">
        <h3>{t.continueWatching}</h3>
      </div>
      <div class="continue-strip">
        {#each history.filter((h) => h.anime) as entry, idx (entry.progress.animeKey)}
          {@const pct =
            entry.progress.durationSec > 0
              ? Math.min(100, (entry.progress.positionSec / entry.progress.durationSec) * 100)
              : 15}
          <button
            class="cw-card"
            data-tv-autofocus={idx === 0 ? "" : undefined}
            onclick={() => entry.anime && onSelect(entry.anime)}
          >
            <div class="cw-thumb">
              {#if entry.anime?.posterUrl}
                <img src={entry.anime.posterUrl} alt={pickAnimeTitle(entry.anime, titleLang)} loading="lazy" />
              {/if}
              <span class="cw-play">▶</span>
              <div class="cw-progress"><div class="cw-fill" style="width: {pct}%"></div></div>
            </div>
            <div class="cw-info">
              <div class="cw-title">{entry.anime ? pickAnimeTitle(entry.anime, titleLang) : ""}</div>
              <div class="cw-sub">
                {t.epShort} {entry.progress.lastEpisode} · {formatClock(entry.progress.positionSec)}
              </div>
              {#if entry.progress.preferredVoiceoverName}
                <div class="cw-voice">{entry.progress.preferredVoiceoverName}</div>
              {/if}
            </div>
          </button>
        {/each}
      </div>
    </section>
  {/if}

  {#if !tvMode && !query.trim() && !loading && currentHero}
    {@const heroPrimary = pickAnimeTitle(currentHero, titleLang)}
    {@const heroSecondary = pickSecondaryTitle(currentHero, titleLang)}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <section
      class="hero"
      onmouseenter={() => (heroPaused = true)}
      onmouseleave={() => (heroPaused = false)}
      ontouchstart={handleHeroTouchStart}
      ontouchend={handleHeroTouchEnd}
    >
      <div class="hero-vignette"></div>
      {#key currentHero.animeKey + heroIdx}
        {#if currentHero.posterUrl}
          <img class="hero-bg hero-fade" src={currentHero.posterUrl} alt="" aria-hidden="true" />
        {/if}

        <div class="hero-body hero-fade">
          <div class="hero-meta">
            <span class="hero-pill accent">{sourceLabel(currentHero)}</span>
            {#if currentHero.score}
              <span class="hero-pill gold">★ {currentHero.score.toFixed(1)}</span>
            {/if}
            {#if currentHero.year}
              <span class="hero-pill">{currentHero.year}</span>
            {/if}
            {#if currentHero.kind}
              <span class="hero-pill">{currentHero.kind.toUpperCase()}</span>
            {/if}
          </div>

          <h1 class="hero-title">{heroPrimary}</h1>
          {#if heroSecondary}
            <div class="hero-en">{heroSecondary}</div>
          {/if}
          {#if currentHero.genres.length > 0}
            <div class="hero-genres">{currentHero.genres.slice(0, 4).join(" · ")}</div>
          {/if}

          <div class="hero-actions">
            <button
              class="btn primary"
              data-tv-autofocus={history.length === 0 ? "" : undefined}
              onclick={() => onSelect(currentHero)}
            >
              {t.watchNow}
            </button>
            <button
              class="btn"
              onclick={() => onToggleFavorite(currentHero)}
            >
              {favoriteKeys.has(currentHero.animeKey) ? t.inFavorites : t.addToFavorites}
            </button>
          </div>
        </div>

        {#if currentHero.posterUrl}
          <img class="hero-poster hero-fade" src={currentHero.posterUrl} alt={heroPrimary} />
        {/if}
      {/key}

      {#if featured.length > 1 && !tvMode}
        <button
          type="button"
          class="hero-arrow prev"
          data-tv-ignore
          onclick={() => selectHero(heroIdx - 1)}
          aria-label={t.prevSlide}
        >
          ‹
        </button>
        <button
          type="button"
          class="hero-arrow next"
          data-tv-ignore
          onclick={() => selectHero(heroIdx + 1)}
          aria-label={t.nextSlide}
        >
          ›
        </button>

        <div class="hero-dots" data-tv-ignore>
          {#each featured as _, idx}
            <button
              class="dot-btn {heroIdx % featured.length === idx ? 'active' : ''}"
              onclick={() => selectHero(idx)}
              aria-label={`Slide ${idx + 1}`}
            ></button>
          {/each}
        </div>
      {/if}
    </section>
  {/if}

  <form class="toolbar" onsubmit={submitSearch}>
    {#if tvMode || isAndroidPlatform}
      <button
        type="button"
        class="btn voice-btn {voiceListening ? 'listening' : ''}"
        onclick={triggerVoiceSearch}
        title={t.voiceSearchBtn}
      >
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
          <rect x="9" y="2" width="6" height="12" rx="3" />
          <path d="M5 10a7 7 0 0 0 14 0" />
          <path d="M12 19v3" />
          <path d="M8 22h8" />
        </svg>
        <span>{voiceListening ? t.voiceListening : t.voiceSearchBtn}</span>
      </button>
    {/if}

    <input
      class="search-input"
      type="text"
      bind:value={query}
      placeholder={t.searchPlaceholder}
    />

    {#if query && tvMode}
      <button
        type="button"
        class="btn sm"
        onclick={() => {
          query = "";
          onSearch("", order, 1, sourceMode);
        }}
        title={t.clear}
      >
        ✕
      </button>
    {/if}

    <button class="btn primary" type="submit">{t.findBtn}</button>

    <div class="mode-switch">
      <button
        type="button"
        class="mode-btn {sourceMode === 'providers' ? 'active' : ''}"
        onclick={() => {
          sourceMode = "providers";
          quickFilter = "all";
          onSearch(query, order, 1, "providers");
        }}
      >
        {t.modeProviders}
      </button>
      <button
        type="button"
        class="mode-btn {sourceMode === 'shikimori' ? 'active' : ''}"
        onclick={() => {
          sourceMode = "shikimori";
          quickFilter = "all";
          onSearch(query, order, 1, "shikimori");
        }}
      >
        {t.modeShikimori}
      </button>
    </div>

    {#if sourceMode === "shikimori"}
      {#if tvMode}
        <div class="mode-switch">
          {#each [
            { id: "popularity", label: t.sortPopularity },
            { id: "ranked", label: t.sortRanked },
            { id: "aired_on", label: t.sortAired },
          ] as opt (opt.id)}
            <button
              type="button"
              class="mode-btn {order === opt.id ? 'active' : ''}"
              onclick={() => {
                order = opt.id;
                onSearch(query, opt.id, 1, sourceMode);
              }}
            >
              {opt.label}
            </button>
          {/each}
        </div>
      {:else}
        <select
          class="select-box"
          bind:value={order}
          onchange={() => onSearch(query, order, 1, sourceMode)}
        >
          <option value="popularity">{t.sortPopularity}</option>
          <option value="ranked">{t.sortRanked}</option>
          <option value="aired_on">{t.sortAired}</option>
        </select>
      {/if}
    {/if}
  </form>

  {#if voiceError}
    <div class="banner error">{voiceError}</div>
  {/if}

  <div class="filter-strip">
    {#each filterChips as chip (chip.id)}
      <button
        type="button"
        class="pill filter-pill {quickFilter === chip.id ? 'active' : ''}"
        onclick={() => (quickFilter = chip.id)}
      >
        {chip.label}
      </button>
    {/each}
  </div>

  {#if error}
    <div class="banner error">{t.loadError}: {error}</div>
  {/if}

  {#if loading}
    <div class="grid">
      {#each Array(12) as _}
        <div class="card skeleton"></div>
      {/each}
    </div>
  {:else if filteredItems.length === 0}
    <div class="empty">{t.nothingFound}</div>
  {:else}
    <div class="grid">
      {#each filteredItems as anime, idx (anime.animeKey + (anime.sourceHint ?? ""))}
        {@const isFav = favoriteKeys.has(anime.animeKey)}
        {@const displayTitle = pickAnimeTitle(anime, titleLang)}
        {@const prog = historyMap.get(anime.animeKey)}
        {@const progPct =
          prog && prog.durationSec > 0
            ? Math.min(100, Math.max(8, (prog.positionSec / prog.durationSec) * 100))
            : prog
              ? 20
              : 0}
        <div
          class="card"
          role="button"
          tabindex="0"
          data-tv-focusable
          data-tv-autofocus={idx === 0 && history.length === 0 ? "" : undefined}
          onfocus={() => {
            if (tvMode && hasMore && !loadingMore && idx >= filteredItems.length - 8) {
              onLoadMore();
            }
          }}
          onclick={() => onSelect(anime)}
          onkeydown={(e) => e.key === "Enter" && onSelect(anime)}
        >
          <div class="poster-box">
            {#if anime.posterUrl}
              <img src={anime.posterUrl} alt={displayTitle} loading="lazy" decoding="async" />
            {:else}
              <div class="no-poster">{t.noPoster}</div>
            {/if}
            <div class="poster-grad"></div>
            <div class="card-play">▶</div>

            {#if anime.score}
              <span class="badge score">★ {anime.score.toFixed(1)}</span>
            {/if}

            {#if !tvMode}
              <button
                type="button"
                class="fav-btn {isFav ? 'active' : ''}"
                data-tv-ignore
                onclick={(e) => {
                  e.stopPropagation();
                  onToggleFavorite(anime);
                }}
                title={isFav ? t.removeFavoriteTitle : t.addToFavorites}
              >
                {isFav ? "♥" : "♡"}
              </button>
            {:else if isFav}
              <span class="fav-indicator" aria-hidden="true">♥</span>
            {/if}

            {#if !tvMode}
              <span class="badge source">{sourceLabel(anime)}</span>
            {/if}
            {#if prog}
              <span class="badge ep-prog">{t.epAbbr} {prog.lastEpisode}</span>
              <div class="card-progress"><div class="card-fill" style="width: {progPct}%"></div></div>
            {/if}
          </div>
          <div class="card-body">
            <div class="title" title={displayTitle}>{displayTitle}</div>
            <div class="meta">
              {anime.kind?.toUpperCase() ?? "TV"}
              {#if anime.year}
                · {anime.year}
              {/if}
              {#if anime.episodesTotal}
                · {anime.episodesTotal} {t.epUnit}
              {/if}
            </div>
          </div>
        </div>
      {/each}
    </div>

    <div class="scroll-footer" bind:this={sentinelEl}>
      {#if loadingMore}
        <div class="loading-more">
          <span class="spinner"></span>
          <span>{t.loadingMore}</span>
        </div>
      {:else if hasMore}
        <button class="btn sm" onclick={onLoadMore}>{t.loadMore}</button>
      {:else}
        <span class="end-label">{t.loadedCount}: {filteredItems.length}</span>
      {/if}
    </div>
  {/if}

  {#if items.length > 0 && !tvMode}
    <div class="quick-nav" data-tv-ignore>
      {#if showTopBtn}
        <button class="quick-btn" onclick={scrollToTop} title={t.scrollTop}>↑</button>
      {/if}
      <button class="quick-btn" onclick={scrollToBottom} title={t.scrollBottom}>↓</button>
    </div>
  {/if}
</div>

<style>
  .catalog-wrap {
    display: flex;
    flex-direction: column;
    gap: 18px;
    height: 100%;
    overflow-y: auto;
    overflow-anchor: none;
    padding: 18px 22px 32px;
  }

  .catalog-wrap > * {
    flex-shrink: 0;
  }

  .section {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .sec-head h3 {
    margin: 0;
    font-size: 15px;
    font-weight: 700;
    color: #eef1fa;
  }

  .continue-strip {
    display: flex;
    gap: 12px;
    overflow-x: auto;
    padding-bottom: 6px;
  }

  .cw-card {
    flex: 0 0 265px;
    display: flex;
    gap: 10px;
    padding: 8px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 12px;
    text-align: left;
    transition: border-color 0.15s, background 0.15s;
  }

  .cw-card:hover {
    border-color: rgba(var(--accent-rgb), 0.65);
    background: var(--surface-2);
  }

  .cw-thumb {
    position: relative;
    width: 62px;
    height: 86px;
    border-radius: 8px;
    overflow: hidden;
    background: #10121c;
    flex-shrink: 0;
  }

  .cw-thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .cw-play {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    background: rgba(0, 0, 0, 0.35);
    font-size: 16px;
    opacity: 0;
    transition: opacity 0.15s;
  }

  .cw-card:hover .cw-play {
    opacity: 1;
  }

  .cw-progress {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 3px;
    background: rgba(255, 255, 255, 0.2);
  }

  .cw-fill {
    height: 100%;
    background: var(--accent);
  }

  .cw-info {
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 4px;
    min-width: 0;
  }

  .cw-title {
    font-size: 13px;
    font-weight: 600;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .cw-sub {
    font-size: 11.5px;
    color: var(--accent-hover);
    font-weight: 500;
  }

  .cw-voice {
    font-size: 11px;
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .hero {
    position: relative;
    min-height: 242px;
    border-radius: 16px;
    overflow: hidden;
    contain: layout paint;
    border: 1px solid rgba(255, 255, 255, 0.09);
    background: #131624;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 18px 26px 32px;
    gap: 22px;
  }

  .hero-bg {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    filter: blur(14px);
    transform: scale(1.08) translateZ(0);
    opacity: 0.36;
    pointer-events: none;
  }

  .hero-vignette {
    position: absolute;
    inset: 0;
    z-index: 1;
    background: linear-gradient(
      95deg,
      rgba(12, 14, 22, 0.96) 0%,
      rgba(12, 14, 22, 0.78) 55%,
      rgba(12, 14, 22, 0.5) 100%
    );
    pointer-events: none;
  }

  .hero-body {
    position: relative;
    z-index: 2;
    display: flex;
    flex-direction: column;
    gap: 10px;
    max-width: 65%;
  }

  .hero-meta {
    display: flex;
    flex-wrap: wrap;
    gap: 7px;
  }

  .hero-pill {
    padding: 3px 9px;
    border-radius: 999px;
    font-size: 11px;
    font-weight: 600;
    background: rgba(18, 22, 34, 0.85);
    border: 1px solid rgba(255, 255, 255, 0.1);
  }

  .hero-pill.accent {
    background: rgba(var(--accent-rgb), 0.85);
    color: #fff;
  }

  .hero-pill.gold {
    color: #fbbf24;
  }

  .hero-title {
    margin: 0;
    font-size: 23px;
    line-height: 1.2;
    font-weight: 800;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .hero-en {
    font-size: 13px;
    color: #b8c0d9;
  }

  .hero-genres {
    font-size: 12px;
    color: var(--muted);
  }

  .hero-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    margin-top: 4px;
  }

  .hero-poster {
    position: relative;
    z-index: 2;
    width: 136px;
    height: 192px;
    object-fit: cover;
    border-radius: 12px;
    box-shadow: 0 14px 32px rgba(0, 0, 0, 0.55);
    border: 1px solid rgba(255, 255, 255, 0.16);
    flex-shrink: 0;
  }

  .hero-fade {
    animation: heroFadeIn 0.28s ease;
  }

  @keyframes heroFadeIn {
    from {
      opacity: 0;
      transform: translateY(4px);
    }
    to {
      opacity: 1;
      transform: translateY(0);
    }
  }

  .hero-arrow {
    position: absolute;
    top: 50%;
    transform: translateY(-50%);
    z-index: 4;
    width: 34px;
    height: 34px;
    border-radius: 50%;
    background: rgba(12, 14, 22, 0.86);
    border: 1px solid rgba(255, 255, 255, 0.16);
    color: #fff;
    font-size: 20px;
    line-height: 1;
    display: grid;
    place-items: center;
    opacity: 0;
    transition: opacity 0.16s, background 0.14s, border-color 0.14s;
  }

  .hero-arrow.prev {
    left: 10px;
  }

  .hero-arrow.next {
    right: 10px;
  }

  @media (hover: hover) {
    .hero:hover .hero-arrow,
    .hero-arrow:focus-visible {
      opacity: 1;
    }

    .hero-arrow:hover {
      background: var(--accent);
      border-color: transparent;
    }
  }

  .hero-dots {
    position: absolute;
    right: 26px;
    bottom: 7px;
    z-index: 3;
    display: flex;
    gap: 6px;
  }

  .dot-btn {
    width: 8px;
    height: 8px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.3);
    transition: width 0.18s, background 0.18s;
  }

  .dot-btn.active {
    width: 22px;
    background: var(--accent);
  }

  .toolbar {
    display: flex;
    gap: 10px;
    flex-wrap: wrap;
    align-items: center;
  }

  .mode-switch {
    display: inline-flex;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 10px;
    padding: 3px;
    gap: 3px;
  }

  .mode-btn {
    padding: 6px 12px;
    border-radius: 7px;
    font-size: 12.5px;
    font-weight: 500;
    color: var(--muted);
    transition: background 0.15s, color 0.15s;
  }

  .mode-btn.active {
    background: var(--accent);
    color: #fff;
  }

  .search-input {
    flex: 1;
    min-width: 200px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 10px;
    padding: 8px 13px;
    outline: none;
  }

  .search-input:focus {
    border-color: var(--accent);
  }

  .select-box {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 10px;
    padding: 8px 12px;
    outline: none;
  }

  .filter-strip {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    flex-shrink: 0;
  }

  .filter-pill {
    flex-shrink: 0;
    scroll-snap-align: start;
    transition: background 0.15s, border-color 0.15s, color 0.15s;
  }

  .filter-pill:hover {
    border-color: rgba(var(--accent-rgb), 0.55);
    color: var(--text);
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(172px, 1fr));
    gap: 16px;
  }

  .card {
    display: flex;
    flex-direction: column;
    text-align: left;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    overflow: hidden;
    cursor: pointer;
    contain: layout paint;
    content-visibility: auto;
    contain-intrinsic-size: 180px 310px;
    transition: border-color 0.15s, background-color 0.15s;
  }

  .card:hover {
    border-color: rgba(var(--accent-rgb), 0.72);
    background: var(--surface-2);
  }

  .card.skeleton {
    height: 290px;
    background: linear-gradient(110deg, var(--surface) 25%, var(--surface-2) 50%, var(--surface) 75%);
    background-size: 200% 100%;
    animation: shimmer 1.2s infinite;
  }

  @keyframes shimmer {
    to {
      background-position: -200% 0;
    }
  }

  .poster-box {
    position: relative;
    width: 100%;
    flex-shrink: 0;
    aspect-ratio: 2 / 3;
    background: #10121c;
    overflow: hidden;
  }

  .poster-box img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
    transition: transform 0.25s ease;
  }

  .card-play {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    font-size: 26px;
    color: #fff;
    text-shadow: 0 4px 14px rgba(0, 0, 0, 0.7);
    background: radial-gradient(circle, rgba(var(--accent-rgb), 0.35) 0%, rgba(12, 14, 22, 0.35) 60%, transparent 100%);
    opacity: 0;
    pointer-events: none;
    transition: opacity 0.18s ease;
    z-index: 2;
  }

  @media (hover: hover) {
    .card:hover .poster-box img {
      transform: scale(1.03);
    }

    .card:hover .card-play {
      opacity: 1;
    }
  }

  .card-progress {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 3.5px;
    background: rgba(255, 255, 255, 0.22);
    z-index: 3;
  }

  .card-fill {
    height: 100%;
    background: var(--accent);
  }

  .poster-grad {
    position: absolute;
    inset: 0;
    background: linear-gradient(to top, rgba(12, 14, 22, 0.85) 0%, transparent 45%);
    pointer-events: none;
  }

  .no-poster {
    height: 100%;
    display: grid;
    place-items: center;
    color: var(--muted);
    font-size: 12px;
  }

  .badge {
    position: absolute;
    padding: 3px 7px;
    border-radius: 6px;
    font-size: 10.5px;
    font-weight: 600;
    background: rgba(12, 14, 22, 0.88);
    z-index: 2;
  }

  .badge.score {
    top: 8px;
    left: 8px;
    color: #fbbf24;
  }

  .badge.source {
    bottom: 9px;
    left: 8px;
    color: #e2e8f0;
    border: 1px solid rgba(255, 255, 255, 0.12);
  }

  .badge.ep-prog {
    bottom: 9px;
    right: 8px;
    background: rgba(var(--accent-rgb), 0.86);
    color: #fff;
  }

  .fav-btn {
    position: absolute;
    top: 8px;
    right: 8px;
    width: 28px;
    height: 28px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: rgba(12, 14, 22, 0.84);
    color: #d1d5db;
    font-size: 14px;
    z-index: 3;
    opacity: 0;
    transition: opacity 0.15s, background 0.15s, color 0.15s;
  }

  .card:hover .fav-btn,
  .fav-btn.active {
    opacity: 1;
  }

  .fav-btn.active {
    color: var(--accent-hover);
    background: rgba(var(--accent-rgb), 0.2);
  }

  .fav-btn:hover {
    background: var(--accent);
    color: #fff;
  }

  .card-body {
    padding: 10px 11px 12px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .title {
    font-size: 13px;
    font-weight: 600;
    line-height: 1.3;
    min-height: 2.6em;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .meta {
    font-size: 11.5px;
    color: var(--muted);
  }

  .scroll-footer {
    display: flex;
    justify-content: center;
    align-items: center;
    min-height: 52px;
    padding: 8px 0 4px;
  }

  .loading-more {
    display: inline-flex;
    align-items: center;
    gap: 10px;
    font-size: 13px;
    color: var(--muted);
  }

  .spinner {
    width: 16px;
    height: 16px;
    border: 2px solid rgba(255, 255, 255, 0.16);
    border-top-color: var(--accent);
    border-radius: 50%;
    animation: spin 0.7s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  .end-label {
    font-size: 12.5px;
    color: var(--muted);
  }

  .banner.error {
    padding: 10px 14px;
    border-radius: 8px;
    background: rgba(var(--accent-rgb), 0.14);
    border: 1px solid rgba(var(--accent-rgb), 0.4);
    font-size: 13px;
  }

  .empty {
    padding: 48px 0;
    text-align: center;
    color: var(--muted);
  }

  .quick-nav {
    position: fixed;
    right: 22px;
    bottom: 22px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    z-index: 25;
  }

  .quick-btn {
    width: 38px;
    height: 38px;
    border-radius: 50%;
    background: rgba(21, 24, 36, 0.94);
    border: 1px solid rgba(255, 255, 255, 0.16);
    color: var(--text);
    font-size: 16px;
    font-weight: 700;
    box-shadow: 0 6px 18px rgba(0, 0, 0, 0.45);
    transition: background 0.15s, border-color 0.15s, transform 0.15s;
  }

  .quick-btn:hover {
    background: var(--accent);
    border-color: var(--accent);
    transform: translateY(-1px);
  }

  @media (max-width: 768px) {
    .catalog-wrap {
      padding: 12px 12px calc(88px + env(safe-area-inset-bottom));
      gap: 14px;
    }

    .hero {
      min-height: 185px;
      padding: 16px 16px 14px;
      flex-direction: column;
      align-items: stretch;
      gap: 12px;
    }

    .hero-body {
      max-width: 100%;
    }

    .hero-title {
      font-size: 18px;
    }

    .hero-poster {
      display: none;
    }

    .hero-dots {
      position: relative;
      right: auto;
      bottom: auto;
      align-self: center;
      margin-top: 4px;
      z-index: 3;
    }

    .hero-arrow {
      display: none;
    }

    .filter-strip {
      flex-wrap: nowrap;
      flex-shrink: 0;
      min-height: 40px;
      align-items: center;
      overflow-x: auto;
      padding: 2px 0 4px;
      scrollbar-width: none;
      scroll-snap-type: x proximity;
      -webkit-overflow-scrolling: touch;
    }

    .filter-strip::-webkit-scrollbar {
      display: none;
    }

    .filter-pill {
      min-height: 36px;
      padding: 7px 14px;
      font-size: 12.5px;
    }

    .mode-switch {
      width: 100%;
    }

    .mode-btn {
      flex: 1;
      text-align: center;
      padding: 8px 10px;
    }

    .search-input {
      min-width: 0;
      min-height: 42px;
    }

    .fav-btn {
      opacity: 0.92;
      width: 32px;
      height: 32px;
    }

    .grid {
      grid-template-columns: repeat(auto-fill, minmax(136px, 1fr));
      gap: 10px;
    }

    .quick-nav {
      right: 14px;
      bottom: calc(82px + env(safe-area-inset-bottom));
    }
  }

  :global(html.is-android) .catalog-wrap {
    padding: 12px calc(12px + env(safe-area-inset-right)) calc(88px + env(safe-area-inset-bottom)) calc(12px + env(safe-area-inset-left));
    gap: 14px;
  }

  :global(html.is-android) .continue-strip {
    scroll-snap-type: x proximity;
    -webkit-overflow-scrolling: touch;
  }

  :global(html.is-android) .cw-card {
    scroll-snap-align: start;
    flex: 0 0 248px;
  }

  :global(html.is-android) .hero {
    min-height: 175px;
    padding: 16px 16px 34px;
  }

  @media (max-width: 768px) {
    :global(html.is-android) .hero {
      padding: 16px 16px 14px;
    }
  }

  :global(html.is-android) .hero-title {
    font-size: 18px;
  }

  :global(html.is-android) .mode-switch {
    width: 100%;
  }

  :global(html.is-android) .mode-btn {
    flex: 1;
    text-align: center;
    padding: 8px 10px;
  }

  :global(html.is-android) .search-input {
    min-width: 0;
    min-height: 42px;
  }

  :global(html.is-android) .fav-btn {
    opacity: 0.92;
    width: 34px;
    height: 34px;
  }

  :global(html.is-android) .hero-arrow {
    display: none;
  }

  :global(html.is-android) .filter-strip {
    flex-wrap: nowrap;
    flex-shrink: 0;
    min-height: 40px;
    align-items: center;
    overflow-x: auto;
    padding: 2px 0 4px;
    scrollbar-width: none;
    scroll-snap-type: x proximity;
    -webkit-overflow-scrolling: touch;
  }

  :global(html.is-android) .filter-strip::-webkit-scrollbar {
    display: none;
  }

  :global(html.is-android) .filter-pill {
    min-height: 36px;
    padding: 7px 14px;
    font-size: 12.5px;
  }

  :global(html.is-android) .grid {
    grid-template-columns: repeat(auto-fill, minmax(136px, 1fr));
    gap: 10px;
  }

  :global(html.is-android) .quick-nav {
    right: calc(14px + env(safe-area-inset-right));
    bottom: calc(82px + env(safe-area-inset-bottom));
  }

  :global(html.is-android) .quick-btn {
    width: 42px;
    height: 42px;
  }

  .fav-indicator {
    position: absolute;
    top: 8px;
    right: 8px;
    width: 30px;
    height: 30px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: rgba(12, 14, 22, 0.88);
    color: var(--accent-hover);
    font-size: 16px;
    z-index: 3;
  }

  .voice-btn {
    background: rgba(var(--accent-rgb), 0.16);
    border-color: rgba(var(--accent-rgb), 0.5);
    color: #fff;
    flex-shrink: 0;
  }

  .voice-btn svg {
    width: 16px;
    height: 16px;
    flex-shrink: 0;
  }

  .voice-btn.listening {
    background: var(--accent);
    border-color: var(--accent);
    animation: voicePulse 1.1s ease-in-out infinite;
  }

  @keyframes voicePulse {
    0%, 100% {
      box-shadow: 0 0 0 0 rgba(var(--accent-rgb), 0.55);
    }
    50% {
      box-shadow: 0 0 0 8px rgba(var(--accent-rgb), 0);
    }
  }

  /* ================= Google TV 10-foot Catalog (Compact & Clean) ================= */
  :global(html.is-tv) .catalog-wrap {
    padding: 16px 24px 32px 20px;
    gap: 13px;
  }

  :global(html.is-tv) .section {
    gap: 7px;
  }

  :global(html.is-tv) .sec-head h3 {
    font-size: 16px;
  }

  :global(html.is-tv) .continue-strip {
    gap: 11px;
    padding: 3px 3px 6px;
  }

  :global(html.is-tv) .cw-card {
    flex: 0 0 226px;
    padding: 7px 9px;
    gap: 10px;
    border-radius: 11px;
  }

  :global(html.is-tv) .cw-thumb {
    width: 48px;
    height: 66px;
  }

  :global(html.is-tv) .cw-title {
    font-size: 13.5px;
    line-height: 1.25;
  }

  :global(html.is-tv) .cw-sub {
    font-size: 12px;
  }

  :global(html.is-tv) .cw-voice {
    display: none;
  }

  :global(html.is-tv) .cw-card:global(.tv-focused),
  :global(html.is-tv) .cw-card:focus-visible {
    transform: scale(1.03);
    background: var(--surface-2);
    border-color: var(--accent);
  }

  :global(html.is-tv) .cw-card:global(.tv-focused) .cw-play,
  :global(html.is-tv) .cw-card:focus-visible .cw-play {
    opacity: 1;
  }

  :global(html.is-tv) .toolbar {
    gap: 8px;
  }

  :global(html.is-tv) .mode-switch {
    width: auto;
    padding: 3px;
    gap: 3px;
  }

  :global(html.is-tv) .mode-btn {
    flex: 0 0 auto;
    min-height: 32px;
    padding: 5px 11px;
    font-size: 13px;
    font-weight: 600;
  }

  :global(html.is-tv) .search-input {
    min-width: 180px;
    min-height: 38px;
    padding: 7px 12px;
    font-size: 14px;
    border-radius: 9px;
  }

  :global(html.is-tv) .filter-strip {
    flex-wrap: nowrap;
    overflow-x: auto;
    gap: 7px;
    padding: 2px 2px 4px;
  }

  :global(html.is-tv) .filter-pill {
    min-height: 32px;
    padding: 5px 12px;
    font-size: 13px;
  }

  :global(html.is-tv) .grid {
    grid-template-columns: repeat(auto-fill, minmax(126px, 1fr));
    gap: 13px;
    padding: 4px 3px;
  }

  :global(html.is-tv) .card {
    border-radius: 11px;
    transition: transform 0.14s ease, border-color 0.14s ease, box-shadow 0.14s ease;
  }

  :global(html.is-tv) .card:global(.tv-focused),
  :global(html.is-tv) .card:focus-visible {
    transform: scale(1.05);
    border-color: var(--accent);
    background: var(--surface-2);
  }

  :global(html.is-tv) .card:global(.tv-focused) .card-play,
  :global(html.is-tv) .card:focus-visible .card-play {
    opacity: 1;
  }

  :global(html.is-tv) .card-body {
    padding: 8px 9px 9px;
    gap: 3px;
  }

  :global(html.is-tv) .card .title {
    font-size: 13.5px;
    font-weight: 700;
    line-height: 1.25;
  }

  :global(html.is-tv) .card .meta {
    font-size: 11.5px;
  }

  :global(html.is-tv) .badge {
    font-size: 11px;
    padding: 2px 6px;
  }

  :global(html.is-tv) .fav-indicator {
    width: 24px;
    height: 24px;
    font-size: 13px;
  }
</style>
