<script lang="ts">
  import { mangaImageUrl } from "../lib/api";
  import { getDict, pickAnimeTitle } from "../lib/i18n";
  import type { Lang, MangaHistoryEntry, MangaSummary } from "../lib/types";

  interface Props {
    items: MangaSummary[];
    history: MangaHistoryEntry[];
    favoriteKeys: Set<string>;
    lang: Lang;
    titleLang: Lang;
    loading: boolean;
    loadingMore: boolean;
    hasMore: boolean;
    error: string | null;
    query: string;
    order: string;
    sourceMode: "shikimori" | "providers";
    onSearch: (q: string, ord?: string, pg?: number, mode?: "shikimori" | "providers") => void;
    onLoadMore: () => void;
    onSelect: (m: MangaSummary) => void;
    onToggleFavorite: (m: MangaSummary) => void;
  }

  let {
    items,
    history,
    favoriteKeys,
    lang,
    titleLang,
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
  let kindFilter = $state<"all" | "manga" | "manhwa" | "manhua">("all");
  let sentinelEl = $state<HTMLDivElement | null>(null);

  const filteredItems = $derived.by(() => {
    if (kindFilter === "all") return items;
    return items.filter((m) => (m.kind ?? "manga").toLowerCase() === kindFilter);
  });

  function submitSearch(e: Event) {
    e.preventDefault();
    onSearch(query, order, 1, sourceMode);
  }

  function changeSourceMode(mode: "shikimori" | "providers") {
    sourceMode = mode;
    onSearch(query, order, 1, mode);
  }

  function changeOrder(ord: string) {
    order = ord;
    onSearch(query, ord, 1, sourceMode);
  }

  function coverFor(m: MangaSummary): string {
    const prov = m.sourceHint?.split(":")[0] ?? "mangadex";
    return mangaImageUrl(m.posterUrl, prov);
  }

  $effect(() => {
    const el = sentinelEl;
    if (!el) return;
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting) && hasMore && !loading && !loadingMore) {
          onLoadMore();
        }
      },
      { rootMargin: "320px" },
    );
    observer.observe(el);
    return () => observer.disconnect();
  });
</script>

<div class="page-view manga-catalog">
  {#if !query.trim() && history.length > 0}
    <section class="continue-section">
      <h2 class="section-title">{t.continueReading}</h2>
      <div class="continue-row">
        {#each history as entry (entry.progress.mangaKey)}
          {#if entry.manga}
            {@const m = entry.manga}
            <button class="continue-card" onclick={() => onSelect(m)}>
              <div class="cc-cover">
                {#if m.posterUrl}
                  <img src={coverFor(m)} alt={pickAnimeTitle(m, titleLang)} loading="lazy" />
                {:else}
                  <div class="no-poster">{t.noPoster}</div>
                {/if}
                <span class="cc-badge">
                  {t.chShort} {entry.progress.lastChapter}
                </span>
              </div>
              <div class="cc-title">{pickAnimeTitle(m, titleLang)}</div>
              {#if entry.progress.totalPages > 0}
                <div class="cc-bar">
                  <div
                    class="cc-bar-fill"
                    style="width: {Math.min(100, Math.round(((entry.progress.lastPage + 1) / entry.progress.totalPages) * 100))}%"
                  ></div>
                </div>
              {/if}
            </button>
          {/if}
        {/each}
      </div>
    </section>
  {/if}

  <div class="toolbar">
    <div class="source-pills">
      <button
        class="pill {sourceMode === 'providers' ? 'active' : ''}"
        onclick={() => changeSourceMode("providers")}
      >
        {t.modeProviders}
      </button>
      <button
        class="pill {sourceMode === 'shikimori' ? 'active' : ''}"
        onclick={() => changeSourceMode("shikimori")}
      >
        {t.modeShikimori}
      </button>
    </div>

    <form class="search-form" onsubmit={submitSearch}>
      <input
        type="text"
        bind:value={query}
        placeholder={t.mangaQuickSearch}
      />
      {#if sourceMode === "shikimori"}
        <select
          class="order-select"
          value={order}
          onchange={(e) => changeOrder((e.currentTarget as HTMLSelectElement).value)}
        >
          <option value="popularity">{t.sortPopularity}</option>
          <option value="ranked">{t.sortRanked}</option>
          <option value="aired_on">{t.sortAired}</option>
        </select>
      {/if}
      <button type="submit" class="primary-btn">{t.findBtn}</button>
    </form>

    <div class="filter-pills">
      {#each [
        { id: "all", label: t.filterAll },
        { id: "manga", label: "Manga" },
        { id: "manhwa", label: "Manhwa" },
        { id: "manhua", label: "Manhua" },
      ] as pill (pill.id)}
        <button
          class="pill {kindFilter === pill.id ? 'active' : ''}"
          onclick={() => (kindFilter = pill.id as typeof kindFilter)}
        >
          {pill.label}
        </button>
      {/each}
    </div>
  </div>

  {#if error}
    <div class="error-banner">{t.loadError}: {error}</div>
  {/if}

  {#if loading && items.length === 0}
    <div class="grid">
      {#each Array(12) as _, i (i)}
        <div class="card skeleton">
          <div class="poster sk-box"></div>
          <div class="sk-line"></div>
          <div class="sk-line short"></div>
        </div>
      {/each}
    </div>
  {:else if filteredItems.length === 0}
    <div class="empty-state">{t.nothingFound}</div>
  {:else}
    <div class="grid">
      {#each filteredItems as m (m.mangaKey)}
        <div class="card">
          <button class="poster-btn" onclick={() => onSelect(m)}>
            <div class="poster">
              {#if m.posterUrl}
                <img src={coverFor(m)} alt={pickAnimeTitle(m, titleLang)} loading="lazy" />
              {:else}
                <div class="no-poster">{t.noPoster}</div>
              {/if}
              {#if m.kind}
                <span class="kind-badge">{m.kind}</span>
              {/if}
              {#if m.year}
                <span class="year-badge">{m.year}</span>
              {/if}
            </div>
          </button>
          <button
            class="fav-btn {favoriteKeys.has(m.mangaKey) ? 'active' : ''}"
            onclick={() => onToggleFavorite(m)}
            title={favoriteKeys.has(m.mangaKey) ? t.removeFavoriteTitle : t.addToFavorites}
          >
            {favoriteKeys.has(m.mangaKey) ? "♥" : "♡"}
          </button>
          <button class="meta-btn" onclick={() => onSelect(m)}>
            <div class="title">{pickAnimeTitle(m, titleLang)}</div>
            {#if m.genres.length > 0}
              <div class="genres">{m.genres.slice(0, 2).join(" • ")}</div>
            {/if}
          </button>
        </div>
      {/each}
    </div>

    <div class="load-more-row" bind:this={sentinelEl}>
      {#if loadingMore}
        <span class="muted">{t.mangaLoadingMore}</span>
      {:else if hasMore}
        <button class="secondary-btn" onclick={onLoadMore}>{t.loadMore}</button>
      {/if}
    </div>
  {/if}
</div>

<style>
  .manga-catalog {
    height: 100%;
    overflow-y: auto;
    -webkit-overflow-scrolling: touch;
    padding: 18px 22px 48px;
    display: flex;
    flex-direction: column;
    gap: 18px;
  }

  .section-title {
    font-size: 16px;
    font-weight: 700;
    margin: 0 0 10px;
  }

  .continue-row {
    display: flex;
    gap: 12px;
    overflow-x: auto;
    padding-bottom: 6px;
  }

  .continue-card {
    flex: 0 0 132px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    text-align: left;
  }

  .cc-cover {
    position: relative;
    width: 132px;
    aspect-ratio: 2 / 3;
    border-radius: 10px;
    overflow: hidden;
    background: var(--surface);
    border: 1px solid var(--border);
  }

  .cc-cover img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .cc-badge {
    position: absolute;
    left: 6px;
    bottom: 6px;
    padding: 2px 7px;
    border-radius: 6px;
    background: rgba(12, 14, 22, 0.85);
    font-size: 11px;
    font-weight: 600;
    color: #fff;
  }

  .cc-title {
    font-size: 12.5px;
    font-weight: 600;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .cc-bar {
    height: 3px;
    border-radius: 99px;
    background: rgba(255, 255, 255, 0.12);
    overflow: hidden;
  }

  .cc-bar-fill {
    height: 100%;
    background: var(--accent);
  }

  .toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .search-form {
    display: flex;
    gap: 8px;
    flex: 1;
    min-width: 220px;
    max-width: 460px;
  }

  .search-form input {
    flex: 1;
    height: 36px;
    padding: 0 12px;
    border-radius: 9px;
    background: var(--surface);
    border: 1px solid var(--border);
    color: var(--text);
    font-size: 13px;
    outline: none;
  }

  .search-form input:focus {
    border-color: rgba(var(--accent-rgb), 0.7);
  }

  .primary-btn,
  .secondary-btn {
    height: 36px;
    padding: 0 14px;
    border-radius: 9px;
    font-size: 13px;
    font-weight: 600;
  }

  .primary-btn {
    background: var(--accent);
    color: #fff;
  }

  .secondary-btn {
    background: var(--surface);
    border: 1px solid var(--border);
    color: var(--text);
  }

  .filter-pills,
  .source-pills {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }

  .order-select {
    height: 36px;
    padding: 0 10px;
    border-radius: 9px;
    background: var(--surface);
    border: 1px solid var(--border);
    color: var(--text);
    font-size: 12.5px;
  }

  .pill {
    padding: 6px 12px;
    border-radius: 999px;
    font-size: 12px;
    font-weight: 600;
    background: rgba(255, 255, 255, 0.05);
    border: 1px solid var(--border);
    color: var(--muted);
  }

  .pill.active {
    background: rgba(var(--accent-rgb), 0.2);
    border-color: rgba(var(--accent-rgb), 0.6);
    color: #fff;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(156px, 1fr));
    gap: 16px;
  }

  .card {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .poster-btn {
    display: block;
    width: 100%;
    padding: 0;
  }

  .poster {
    position: relative;
    width: 100%;
    aspect-ratio: 2 / 3;
    border-radius: 12px;
    overflow: hidden;
    background: var(--surface);
    border: 1px solid var(--border);
    transition: transform 0.16s ease, border-color 0.16s ease;
  }

  .card:hover .poster {
    transform: translateY(-3px);
    border-color: rgba(var(--accent-rgb), 0.55);
  }

  .poster img {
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

  .kind-badge,
  .year-badge {
    position: absolute;
    padding: 2px 7px;
    border-radius: 6px;
    font-size: 10.5px;
    font-weight: 700;
    text-transform: uppercase;
    background: rgba(11, 13, 21, 0.82);
    color: #fff;
  }

  .kind-badge {
    left: 7px;
    top: 7px;
  }

  .year-badge {
    left: 7px;
    bottom: 7px;
  }

  .fav-btn {
    position: absolute;
    top: 7px;
    right: 7px;
    width: 28px;
    height: 28px;
    border-radius: 999px;
    background: rgba(11, 13, 21, 0.78);
    color: rgba(255, 255, 255, 0.85);
    display: grid;
    place-items: center;
    font-size: 14px;
    z-index: 2;
  }

  .fav-btn.active {
    color: #fb7185;
  }

  .meta-btn {
    text-align: left;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .title {
    font-size: 13px;
    font-weight: 600;
    line-height: 1.3;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .genres {
    font-size: 11.5px;
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .error-banner {
    padding: 12px 14px;
    border-radius: 10px;
    background: rgba(225, 29, 72, 0.16);
    border: 1px solid rgba(225, 29, 72, 0.4);
    font-size: 13px;
  }

  .empty-state {
    padding: 48px 16px;
    text-align: center;
    color: var(--muted);
  }

  .load-more-row {
    display: flex;
    justify-content: center;
    padding: 16px 0;
  }

  .muted {
    color: var(--muted);
    font-size: 13px;
  }

  .skeleton .sk-box {
    background: rgba(255, 255, 255, 0.05);
  }

  .sk-line {
    height: 12px;
    border-radius: 6px;
    background: rgba(255, 255, 255, 0.06);
  }

  .sk-line.short {
    width: 65%;
  }

  @media (max-width: 640px) {
    .manga-catalog {
      padding: 12px 12px 72px;
    }
    .grid {
      grid-template-columns: repeat(auto-fill, minmax(118px, 1fr));
      gap: 10px;
    }
  }
</style>
