<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "../lib/api";
  import { formatClock, getDict, pickAnimeTitle } from "../lib/i18n";
  import type { AnimeSummary, FavoriteEntry, HistoryEntry, Lang } from "../lib/types";

  interface Props {
    mode: "history" | "favorites";
    lang: Lang;
    titleLang: Lang;
    onOpenAnime: (anime: AnimeSummary) => void;
  }

  let { mode, lang, titleLang, onOpenAnime }: Props = $props();
  let history = $state<HistoryEntry[]>([]);
  let favorites = $state<FavoriteEntry[]>([]);
  let loading = $state(true);
  const t = $derived(getDict(lang));

  const statusLabels = $derived<Record<string, string>>({
    watching: t.statusWatching,
    planned: t.statusPlanned,
    completed: t.statusCompleted,
    on_hold: t.statusOnHold,
    dropped: t.statusDropped,
  });

  async function load() {
    loading = true;
    try {
      if (mode === "history") {
        history = await api.listHistory(50);
      } else {
        favorites = await api.listFavorites();
      }
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    mode;
    load();
  });

  onMount(load);
</script>

<div class="page-view">
  <h2>{mode === "history" ? t.historyTitle : t.favoritesTitle}</h2>

  {#if loading}
    <div class="empty">{t.loadingText}</div>
  {:else if mode === "history"}
    {#if history.length === 0}
      <div class="empty">{t.historyEmpty}</div>
    {:else}
      <div class="list">
        {#each history as h, idx (h.progress.animeKey)}
          <button
            class="row"
            data-tv-autofocus={idx === 0 ? "" : undefined}
            onclick={() => h.anime && onOpenAnime(h.anime)}
            disabled={!h.anime}
          >
            {#if h.anime?.posterUrl}
              <img class="thumb" src={h.anime.posterUrl} alt={pickAnimeTitle(h.anime, titleLang)} />
            {/if}
            <div class="meta">
              <div class="title">{h.anime ? pickAnimeTitle(h.anime, titleLang) : h.progress.animeKey}</div>
              <div class="sub">
                {t.episodeWord} {h.progress.lastEpisode} · {formatClock(h.progress.positionSec)}
                {#if h.progress.preferredVoiceoverName}
                  · {h.progress.preferredVoiceoverName}
                {/if}
                · {h.progress.preferredQuality}
              </div>
            </div>
            <span class="pill">{t.openBtn}</span>
          </button>
        {/each}
      </div>
    {/if}
  {:else}
    {#if favorites.length === 0}
      <div class="empty">{t.favoritesEmpty}</div>
    {:else}
      <div class="list">
        {#each favorites as f, idx (f.animeKey)}
          <button
            class="row"
            data-tv-autofocus={idx === 0 ? "" : undefined}
            onclick={() => f.anime && onOpenAnime(f.anime)}
            disabled={!f.anime}
          >
            {#if f.anime?.posterUrl}
              <img class="thumb" src={f.anime.posterUrl} alt={pickAnimeTitle(f.anime, titleLang)} />
            {/if}
            <div class="meta">
              <div class="title">{f.anime ? pickAnimeTitle(f.anime, titleLang) : f.animeKey}</div>
              <div class="sub">
                {statusLabels[f.listStatus] ?? f.listStatus} · {t.episodesWatched}: {f.watchedEpisodes}
              </div>
            </div>
            <span class="pill">{statusLabels[f.listStatus] ?? f.listStatus}</span>
          </button>
        {/each}
      </div>
    {/if}
  {/if}
</div>

<style>
  h2 {
    margin: 0;
    font-size: 19px;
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
    padding: 10px 14px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 10px;
    text-align: left;
  }

  .row:hover {
    border-color: rgba(var(--accent-rgb), 0.5);
  }

  .thumb {
    width: 44px;
    height: 62px;
    object-fit: cover;
    border-radius: 6px;
  }

  .meta {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .title {
    font-size: 14px;
    font-weight: 600;
  }

  .sub {
    font-size: 12px;
    color: var(--muted);
  }

  .empty {
    padding: 48px 0;
    text-align: center;
    color: var(--muted);
  }

  @media (max-width: 768px) {
    .meta {
      min-width: 0;
    }

    .title,
    .sub {
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
  }

  :global(html.is-android) .meta {
    min-width: 0;
  }

  :global(html.is-android) .title,
  :global(html.is-android) .sub {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* ================= Google TV History & Favorites ================= */
  :global(html.is-tv) h2 {
    font-size: 24px;
  }

  :global(html.is-tv) .list {
    gap: 14px;
  }

  :global(html.is-tv) .row {
    padding: 14px 18px;
    gap: 18px;
    border-radius: 14px;
  }

  :global(html.is-tv) .row:global(.tv-focused),
  :global(html.is-tv) .row:focus-visible {
    transform: scale(1.015);
    background: var(--surface-2);
    border-color: var(--accent);
  }

  :global(html.is-tv) .thumb {
    width: 62px;
    height: 88px;
    border-radius: 8px;
  }

  :global(html.is-tv) .title {
    font-size: 17px;
  }

  :global(html.is-tv) .sub {
    font-size: 14px;
  }
</style>
