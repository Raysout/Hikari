<script lang="ts">
  import { onMount } from "svelte";
  import { api, mangaImageUrl } from "../lib/api";
  import { getDict, pickAnimeTitle } from "../lib/i18n";
  import type {
    Lang,
    MangaFavoriteEntry,
    MangaHistoryEntry,
    MangaSummary,
  } from "../lib/types";

  interface Props {
    mode: "history" | "favorites";
    lang: Lang;
    titleLang: Lang;
    onOpenManga: (m: MangaSummary) => void;
  }

  let { mode, lang, titleLang, onOpenManga }: Props = $props();
  const t = $derived(getDict(lang));

  let loading = $state(true);
  let history = $state<MangaHistoryEntry[]>([]);
  let favorites = $state<MangaFavoriteEntry[]>([]);

  async function load() {
    loading = true;
    try {
      if (mode === "history") {
        history = await api.listMangaHistory(60);
      } else {
        favorites = await api.listMangaFavorites();
      }
    } finally {
      loading = false;
    }
  }

  async function removeFav(mangaKey: string) {
    await api.removeMangaFavorite(mangaKey).catch(() => {});
    favorites = favorites.filter((f) => f.mangaKey !== mangaKey);
  }

  function coverFor(m: MangaSummary): string {
    const prov = m.sourceHint?.split(":")[0] ?? "mangadex";
    return mangaImageUrl(m.posterUrl, prov);
  }

  $effect(() => {
    void mode;
    void load();
  });

  onMount(() => {
    void load();
  });
</script>

<div class="page-view lib-view">
  <div class="header">
    <h2>{mode === "history" ? t.historyTitle : t.favoritesTitle} · {t.modeManga}</h2>
    <button class="refresh-btn" onclick={load}>{t.refreshBtn}</button>
  </div>

  {#if loading}
    <div class="empty">{t.loadingText}</div>
  {:else if mode === "history"}
    {#if history.length === 0}
      <div class="empty">{t.mangaHistoryEmpty}</div>
    {:else}
      <div class="list">
        {#each history as item (item.progress.mangaKey)}
          {#if item.manga}
            {@const m = item.manga}
            <div class="row">
              <div class="thumb">
                {#if m.posterUrl}
                  <img src={coverFor(m)} alt={pickAnimeTitle(m, titleLang)} loading="lazy" />
                {/if}
              </div>
              <div class="meta">
                <div class="title">{pickAnimeTitle(m, titleLang)}</div>
                <div class="sub">
                  {t.chShort} {item.progress.lastChapter}
                  {#if item.progress.totalPages > 0}
                    · {t.pageOf} {item.progress.lastPage + 1}/{item.progress.totalPages}
                  {/if}
                </div>
              </div>
              <button class="primary-btn" onclick={() => onOpenManga(m)}>{t.openBtn}</button>
            </div>
          {/if}
        {/each}
      </div>
    {/if}
  {:else if favorites.length === 0}
    <div class="empty">{t.mangaFavoritesEmpty}</div>
  {:else}
    <div class="list">
      {#each favorites as fav (fav.mangaKey)}
        {#if fav.manga}
          {@const m = fav.manga}
          <div class="row">
            <div class="thumb">
              {#if m.posterUrl}
                <img src={coverFor(m)} alt={pickAnimeTitle(m, titleLang)} loading="lazy" />
              {/if}
            </div>
            <div class="meta">
              <div class="title">{pickAnimeTitle(m, titleLang)}</div>
              <div class="sub">{fav.listStatus}</div>
            </div>
            <div class="row-actions">
              <button class="primary-btn" onclick={() => onOpenManga(m)}>{t.openBtn}</button>
              <button class="ghost-btn" onclick={() => removeFav(fav.mangaKey)}>{t.removeBtn}</button>
            </div>
          </div>
        {/if}
      {/each}
    </div>
  {/if}
</div>

<style>
  .lib-view {
    height: 100%;
    overflow-y: auto;
    -webkit-overflow-scrolling: touch;
    padding: 20px 24px 64px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .header h2 {
    margin: 0;
    font-size: 18px;
  }

  .refresh-btn,
  .ghost-btn {
    padding: 7px 12px;
    border-radius: 8px;
    background: rgba(255, 255, 255, 0.06);
    border: 1px solid var(--border);
    color: var(--text);
    font-size: 12.5px;
  }

  .primary-btn {
    padding: 7px 14px;
    border-radius: 8px;
    background: var(--accent);
    color: #fff;
    font-weight: 600;
    font-size: 12.5px;
  }

  .empty {
    padding: 48px 16px;
    text-align: center;
    color: var(--muted);
  }

  .list {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 10px 12px;
    border-radius: 12px;
    background: var(--surface);
    border: 1px solid var(--border);
  }

  .thumb {
    width: 48px;
    height: 68px;
    border-radius: 7px;
    overflow: hidden;
    background: rgba(255, 255, 255, 0.05);
    flex-shrink: 0;
  }

  .thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .meta {
    flex: 1;
    min-width: 0;
  }

  .title {
    font-weight: 600;
    font-size: 14px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .sub {
    font-size: 12px;
    color: var(--muted);
    margin-top: 3px;
  }

  .row-actions {
    display: flex;
    gap: 8px;
  }
</style>
