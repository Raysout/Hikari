<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "../lib/api";
  import { syncDiscordDetails } from "../lib/discord";
  import { formatClock, getDict, pickAnimeTitle, pickSecondaryTitle } from "../lib/i18n";
  import { focusFirstInScope } from "../lib/tvNav";
  import type {
    AnimeDetails,
    AnimeSummary,
    EpisodeInfo,
    Lang,
    ProviderSourceMatch,
    VoiceoverOption,
    WatchProgress,
  } from "../lib/types";

  interface Props {
    anime: AnimeSummary;
    lang: Lang;
    titleLang: Lang;
    tvMode?: boolean;
    onClose: () => void;
    onPlay: (ctx: {
      details: AnimeDetails;
      source: ProviderSourceMatch;
      voiceover: VoiceoverOption;
      episode: EpisodeInfo;
      preferredQuality: string;
      startSec: number;
    }) => void;
    onDownloadQueued: () => void;
  }

  let { anime, lang, titleLang, tvMode = false, onClose, onPlay, onDownloadQueued }: Props = $props();
  const t = $derived(getDict(lang));
  let modalEl: HTMLDivElement | undefined = $state();

  let details = $state<AnimeDetails | null>(null);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let progress = $state<WatchProgress | null>(null);

  let selectedSourceIdx = $state(0);
  let selectedVoiceIdx = $state(0);
  let preferredQuality = $state("1080p");
  let favStatus = $state("none");
  let downloadingEp = $state<number | null>(null);
  let batchMsg = $state<string | null>(null);
  let voiceFilter = $state("");
  let epRangeIdx = $state(0);
  let epReversed = $state(false);

  const EP_CHUNK = 24;

  const currentSource = $derived(details?.sources[selectedSourceIdx] ?? null);
  const currentVoice = $derived(currentSource?.voiceovers[selectedVoiceIdx] ?? null);

  const visibleVoiceovers = $derived.by(() => {
    const list = currentSource?.voiceovers ?? [];
    const q = voiceFilter.trim().toLowerCase();
    return list
      .map((vo, idx) => ({ vo, idx }))
      .filter(({ vo }) => !q || vo.name.toLowerCase().includes(q));
  });

  const sortedEpisodes = $derived.by(() => {
    const eps = currentVoice?.episodes ?? [];
    return epReversed ? [...eps].reverse() : eps;
  });

  const epRanges = $derived.by(() => {
    const total = sortedEpisodes.length;
    if (total <= EP_CHUNK) return [] as Array<{ label: string; start: number; end: number }>;
    const chunks: Array<{ label: string; start: number; end: number }> = [];
    for (let i = 0; i < total; i += EP_CHUNK) {
      const slice = sortedEpisodes.slice(i, i + EP_CHUNK);
      const firstNum = slice[0]?.number ?? i + 1;
      const lastNum = slice[slice.length - 1]?.number ?? Math.min(total, i + EP_CHUNK);
      chunks.push({ label: `${firstNum}–${lastNum}`, start: i, end: i + EP_CHUNK });
    }
    return chunks;
  });

  const visibleEpisodes = $derived.by(() => {
    if (epRanges.length === 0) return sortedEpisodes;
    const range = epRanges[epRangeIdx] ?? epRanges[0];
    return sortedEpisodes.slice(range.start, range.end);
  });

  $effect(() => {
    if (epRangeIdx >= epRanges.length) {
      epRangeIdx = 0;
    }
  });

  $effect(() => {
    if (details) {
      syncDiscordDetails(details.summary, currentSource?.providerName, titleLang, lang);
    }
  });

  onMount(async () => {
    try {
      const [d, p] = await Promise.all([
        api.getAnimeDetails(anime),
        api.getWatchProgress(anime.animeKey),
      ]);
      details = d;
      progress = p;

      if (p) {
        preferredQuality = p.preferredQuality || "1080p";
        if (p.preferredProviderId) {
          const sIdx = d.sources.findIndex((s) => s.providerId === p.preferredProviderId);
          if (sIdx >= 0) {
            selectedSourceIdx = sIdx;
            if (p.preferredVoiceoverId) {
              const vIdx = d.sources[sIdx].voiceovers.findIndex(
                (v) => v.id === p.preferredVoiceoverId,
              );
              if (vIdx >= 0) selectedVoiceIdx = vIdx;
            }
          }
        }
        const activeEps =
          d.sources[selectedSourceIdx]?.voiceovers[selectedVoiceIdx]?.episodes ?? [];
        if (activeEps.length > EP_CHUNK) {
          const curIdx = activeEps.findIndex((e) => Math.abs(e.number - p.lastEpisode) < 0.01);
          if (curIdx >= 0) epRangeIdx = Math.floor(curIdx / EP_CHUNK);
        }
      }
    } catch (e) {
      error = String(e);
    } finally {
      loading = false;
      if (tvMode) {
        window.setTimeout(() => {
          focusFirstInScope(modalEl);
        }, 40);
      }
    }
  });

  function playEpisode(ep: EpisodeInfo, resume = false) {
    if (!details || !currentSource || !currentVoice) return;
    const startSec =
      resume && progress && Math.abs(progress.lastEpisode - ep.number) < 0.01
        ? progress.positionSec
        : 0;
    onPlay({
      details,
      source: currentSource,
      voiceover: currentVoice,
      episode: ep,
      preferredQuality,
      startSec,
    });
  }

  function resumeLast() {
    if (!currentVoice || !progress) return;
    const ep =
      currentVoice.episodes.find((e) => Math.abs(e.number - progress!.lastEpisode) < 0.01) ??
      currentVoice.episodes[0];
    if (ep) playEpisode(ep, true);
  }

  async function queueDownload(ep: EpisodeInfo) {
    if (!details || !currentSource || !currentVoice) return;
    downloadingEp = ep.number;
    try {
      const res = await api.getEpisodeStreams({
        providerId: currentSource.providerId,
        episodeRef: ep.episodeRef,
        animeKey: details.summary.animeKey,
        episodeNum: ep.number,
        voiceoverId: currentVoice.id,
      });
      const chosen =
        res.streams.find((s) => s.quality === preferredQuality) ?? res.streams[0];
      if (!chosen) throw new Error(t.noStreamsErr);

      await api.startDownload({
        animeKey: details.summary.animeKey,
        animeTitle: pickAnimeTitle(details.summary, titleLang),
        episodeNum: ep.number,
        episodeTitle: ep.title,
        providerId: currentSource.providerId,
        voiceoverId: currentVoice.id,
        voiceoverName: currentVoice.name,
        quality: chosen.quality,
        streamUrl: chosen.url,
        format: chosen.format,
        headers: chosen.headers,
      });
      onDownloadQueued();
      batchMsg = `${t.episodeWord} ${ep.number} (${chosen.quality}) ${t.queuedPrefix}`;
    } catch (e) {
      batchMsg = `${t.downloadErr}: ${String(e)}`;
    } finally {
      downloadingEp = null;
    }
  }

  async function queueAllDownloads() {
    if (!currentVoice) return;
    batchMsg = t.addingBatch;
    for (const ep of currentVoice.episodes) {
      await queueDownload(ep);
    }
    batchMsg = `${t.addedBatch} (${currentVoice.episodes.length})`;
  }

  async function updateFavorite() {
    const key = details?.summary.animeKey ?? anime.animeKey;
    if (favStatus === "none") {
      await api.removeFavorite(key);
    } else {
      const watched = progress ? Math.floor(progress.lastEpisode) : 0;
      await api.setFavorite({
        animeKey: key,
        listStatus: favStatus,
        watchedEpisodes: watched,
      });
      if (details?.summary.shikimoriId) {
        api
          .syncShikiRate({
            shikimoriId: details.summary.shikimoriId,
            status: favStatus,
            episodes: watched,
          })
          .catch(() => {});
      }
    }
  }
</script>

<svelte:window onkeydown={(e) => !tvMode && e.key === "Escape" && onClose()} />

<div class="modal-backdrop" role="presentation" onclick={onClose}>
  <div
    class="modal"
    bind:this={modalEl}
    data-tv-scope="modal"
    role="dialog"
    aria-modal="true"
    tabindex="-1"
    onclick={(e) => e.stopPropagation()}
    onkeydown={(e) => !tvMode && e.key === "Escape" && onClose()}
  >
    <button class="close-btn" onclick={onClose} aria-label={t.close}>✕</button>

    {#if loading}
      <div class="mobile-top-bar">
        <button class="btn sm mobile-back-btn" onclick={onClose}>{t.backBtn}</button>
        <span class="mobile-top-title">{pickAnimeTitle(anime, titleLang)}</span>
      </div>
      <div class="loading-box">{t.searchingSources}</div>
    {:else if error}
      <div class="mobile-top-bar">
        <button class="btn sm mobile-back-btn" onclick={onClose}>{t.backBtn}</button>
        <span class="mobile-top-title">{pickAnimeTitle(anime, titleLang)}</span>
      </div>
      <div class="loading-box error">{error}</div>
    {:else if details}
      {@const primaryTitle = pickAnimeTitle(details.summary, titleLang)}
      {@const secondaryTitle = pickSecondaryTitle(details.summary, titleLang)}

      <div class="mobile-top-bar">
        <button class="btn sm mobile-back-btn" onclick={onClose}>{t.backBtn}</button>
        <span class="mobile-top-title">{primaryTitle}</span>
      </div>

      <div class="header-wrap">
        {#if details.summary.posterUrl}
          <img
            class="header-backdrop"
            src={details.summary.posterUrl}
            alt=""
            aria-hidden="true"
          />
        {/if}
        <div class="header-vignette"></div>

        <div class="header">
          {#if details.summary.posterUrl}
            <img class="cover" src={details.summary.posterUrl} alt={primaryTitle} />
          {/if}
          <div class="info">
            <h2>{primaryTitle}</h2>
            {#if secondaryTitle}
              <div class="sub">{secondaryTitle}</div>
            {/if}
            <div class="chips">
              {#if details.summary.year}<span class="pill">{details.summary.year}</span>{/if}
              {#if details.summary.score}<span class="pill">★ {details.summary.score}</span>{/if}
              {#each details.summary.genres.slice(0, 5) as g}
                <span class="pill">{g}</span>
              {/each}
            </div>
            {#if details.synopsis}
              <p class="synopsis">{details.synopsis.replace(/\[.*?\]/g, "")}</p>
            {/if}

            <div class="actions-row">
              {#if progress && currentVoice}
                <button class="btn primary" data-tv-autofocus onclick={resumeLast}>
                  {t.resumeEpisode} {progress.lastEpisode}, {formatClock(progress.positionSec)})
                </button>
              {:else if currentVoice?.episodes[0]}
                <button
                  class="btn primary"
                  data-tv-autofocus
                  onclick={() => playEpisode(currentVoice.episodes[0])}
                >
                  {t.watchFromFirst}
                </button>
              {/if}

              {#if tvMode}
                <div class="tv-status-pills">
                  {#each [
                    { id: "watching", label: t.statusWatching },
                    { id: "planned", label: t.statusPlanned },
                    { id: "completed", label: t.statusCompleted },
                    { id: "on_hold", label: t.statusOnHold },
                  ] as st (st.id)}
                    <button
                      type="button"
                      class="pill {favStatus === st.id ? 'active' : ''}"
                      onclick={() => {
                        favStatus = favStatus === st.id ? "none" : st.id;
                        updateFavorite();
                      }}
                    >
                      {favStatus === st.id ? `♥ ${st.label}` : st.label}
                    </button>
                  {/each}
                </div>
              {:else}
                <select class="select-box" bind:value={favStatus} onchange={updateFavorite}>
                  <option value="none">{t.addToList}</option>
                  <option value="watching">{t.statusWatching}</option>
                  <option value="planned">{t.statusPlanned}</option>
                  <option value="completed">{t.statusCompleted}</option>
                  <option value="on_hold">{t.statusOnHold}</option>
                  <option value="dropped">{t.statusDropped}</option>
                </select>
              {/if}
            </div>
          </div>
        </div>
      </div>

      {#if details.sources.length === 0}
        <div class="no-sources">
          {t.noSourcesFound}
        </div>
      {:else}
        <div class="controls-bar">
          <div class="group scroll-row">
            <span class="label">{t.sourceLabel}</span>
            {#each details.sources as src, idx}
              <button
                class="pill {selectedSourceIdx === idx ? 'active' : ''}"
                onclick={() => {
                  selectedSourceIdx = idx;
                  selectedVoiceIdx = 0;
                  voiceFilter = "";
                  epRangeIdx = 0;
                }}
              >
                {src.providerName} ({src.voiceovers.length})
              </button>
            {/each}
          </div>

          {#if currentSource}
            <div class="voice-block">
              <div class="voice-head">
                <span class="label">{t.voiceoverLabel}</span>
                {#if currentSource.voiceovers.length > 6}
                  <input
                    class="voice-search"
                    type="text"
                    bind:value={voiceFilter}
                    placeholder={t.voiceSearchPlaceholder}
                  />
                {/if}
                <div class="voice-tools">
                  <span class="label">{t.qualityLabel}</span>
                  {#if tvMode}
                    <div class="tv-quality-pills">
                      {#each ["1080p", "720p", "480p", "360p"] as q (q)}
                        <button
                          type="button"
                          class="pill {preferredQuality === q ? 'active' : ''}"
                          onclick={() => (preferredQuality = q)}
                        >
                          {q}
                        </button>
                      {/each}
                    </div>
                  {:else}
                    <select class="select-box" bind:value={preferredQuality}>
                      <option value="1080p">1080p</option>
                      <option value="720p">720p</option>
                      <option value="480p">480p</option>
                      <option value="360p">360p</option>
                    </select>
                  {/if}
                  <button class="btn sm" onclick={queueAllDownloads}>{t.downloadAll}</button>
                </div>
              </div>

              <div class="voice-list">
                {#each visibleVoiceovers as { vo, idx } (vo.id + idx)}
                  <button
                    type="button"
                    class="voice-chip {selectedVoiceIdx === idx ? 'active' : ''}"
                    onclick={() => {
                      selectedVoiceIdx = idx;
                      epRangeIdx = 0;
                    }}
                  >
                    <span class="voice-name">{vo.name}</span>
                    <span class="voice-kind">{vo.kind === "sub" ? "SUB" : vo.kind === "raw" ? "RAW" : "DUB"}</span>
                    <span class="voice-cnt">{vo.episodes.length}</span>
                  </button>
                {/each}
              </div>
            </div>
          {/if}
        </div>

        {#if batchMsg}
          <div class="toast">{batchMsg}</div>
        {/if}

        {#if currentVoice}
          <div class="ep-toolbar">
            <div class="ep-toolbar-left">
              <span class="ep-section-title">{t.episodesHeader} · {currentVoice.episodes.length}</span>
              {#if currentVoice.episodes.length > 1}
                <button
                  type="button"
                  class="pill sort-pill"
                  onclick={() => {
                    epReversed = !epReversed;
                    epRangeIdx = 0;
                  }}
                >
                  {epReversed ? "N → 1" : "1 → N"}
                </button>
              {/if}
            </div>
            {#if epRanges.length > 0}
              <div class="ep-ranges">
                {#each epRanges as r, idx}
                  <button
                    type="button"
                    class="pill range-pill {epRangeIdx === idx ? 'active' : ''}"
                    onclick={() => (epRangeIdx = idx)}
                  >
                    {r.label}
                  </button>
                {/each}
              </div>
            {/if}
          </div>

          <div class="episodes">
            {#each visibleEpisodes as ep (ep.number + ep.episodeRef)}
              {@const isCurrent = Boolean(progress && Math.abs(progress.lastEpisode - ep.number) < 0.01)}
              {@const isWatched = Boolean(progress && ep.number < progress.lastEpisode - 0.01)}
              {@const epPct =
                isCurrent && progress && progress.durationSec > 0
                  ? Math.min(100, Math.max(8, (progress.positionSec / progress.durationSec) * 100))
                  : isCurrent
                    ? 18
                    : 0}
              <div class="ep-row {isCurrent ? 'current' : ''} {isWatched ? 'watched' : ''}">
                <button class="ep-play" onclick={() => playEpisode(ep, isCurrent)}>
                  <div class="ep-num-row">
                    <span class="ep-num">{t.episodeWord} {ep.number}</span>
                    {#if isCurrent}
                      <span class="ep-tag current">{t.currentTag}</span>
                    {:else if isWatched}
                      <span class="ep-tag watched">✓</span>
                    {/if}
                  </div>
                  {#if ep.title}
                    <span class="ep-title">{ep.title}</span>
                  {/if}
                </button>
                <button
                  class="btn sm ep-dl"
                  disabled={downloadingEp === ep.number}
                  onclick={() => queueDownload(ep)}
                  title={t.downloadEpisodeTitle}
                >
                  {downloadingEp === ep.number ? "..." : "⬇"}
                </button>
                {#if isCurrent}
                  <div class="ep-progress"><div class="ep-fill" style="width: {epPct}%"></div></div>
                {/if}
              </div>
            {/each}
          </div>
        {/if}
      {/if}
    {/if}
  </div>
</div>

<style>
  .modal-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(5, 7, 12, 0.86);
    display: grid;
    place-items: center;
    z-index: 40;
    padding: 24px;
  }

  .modal {
    position: relative;
    width: min(920px, 100%);
    max-height: 90vh;
    overflow-y: auto;
    overflow-x: hidden;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 16px;
    padding: 24px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .modal > * {
    flex-shrink: 0;
  }

  .close-btn {
    position: absolute;
    top: 14px;
    right: 14px;
    z-index: 6;
    width: 34px;
    height: 34px;
    border-radius: 10px;
    background: rgba(12, 14, 22, 0.88);
    border: 1px solid rgba(255, 255, 255, 0.14);
    font-size: 15px;
  }

  .close-btn:hover {
    background: var(--accent);
    border-color: transparent;
  }

  .mobile-top-bar {
    display: none;
  }

  .header-wrap {
    position: relative;
    margin: -24px -24px 0;
    padding: 24px 24px 16px;
    overflow: hidden;
    contain: layout paint;
  }

  .header-backdrop {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    filter: blur(14px);
    transform: scale(1.1) translateZ(0);
    opacity: 0.32;
    pointer-events: none;
  }

  .header-vignette {
    position: absolute;
    inset: 0;
    background: linear-gradient(
      to bottom,
      rgba(21, 24, 36, 0.45) 0%,
      rgba(21, 24, 36, 0.85) 65%,
      var(--surface) 100%
    );
    pointer-events: none;
  }

  .header {
    position: relative;
    z-index: 2;
    display: flex;
    gap: 20px;
  }

  .cover {
    width: 170px;
    height: 248px;
    object-fit: cover;
    border-radius: 12px;
    border: 1px solid rgba(255, 255, 255, 0.14);
    box-shadow: 0 14px 30px rgba(0, 0, 0, 0.5);
    flex-shrink: 0;
  }

  .info {
    display: flex;
    flex-direction: column;
    gap: 8px;
    flex: 1;
    min-width: 0;
  }

  h2 {
    margin: 0;
    font-size: 21px;
    padding-right: 38px;
  }

  .sub {
    color: var(--muted);
    font-size: 13px;
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .synopsis {
    margin: 4px 0;
    font-size: 13px;
    line-height: 1.5;
    color: #cbd2e6;
    max-height: 110px;
    overflow-y: auto;
  }

  .actions-row {
    display: flex;
    gap: 10px;
    flex-wrap: wrap;
    margin-top: auto;
  }

  .select-box {
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: 8px;
    padding: 7px 10px;
    font-size: 13px;
  }

  .controls-bar {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 12px;
    background: var(--bg);
    border-radius: 12px;
    border: 1px solid var(--border);
  }

  .group {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }

  .scroll-row {
    flex-wrap: nowrap;
    flex-shrink: 0;
    overflow-x: auto;
    scrollbar-width: none;
    -webkit-overflow-scrolling: touch;
  }

  .scroll-row::-webkit-scrollbar {
    display: none;
  }

  .scroll-row > * {
    flex-shrink: 0;
  }

  .label {
    font-size: 12.5px;
    color: var(--muted);
  }

  .voice-block {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .voice-head {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    justify-content: space-between;
  }

  .voice-search {
    flex: 1;
    min-width: 140px;
    max-width: 220px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 8px;
    padding: 5px 10px;
    font-size: 12px;
    outline: none;
  }

  .voice-search:focus {
    border-color: var(--accent);
  }

  .voice-tools {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    margin-left: auto;
  }

  .voice-list {
    display: flex;
    flex-wrap: wrap;
    flex-shrink: 0;
    gap: 7px;
    max-height: 112px;
    overflow-y: auto;
  }

  .voice-chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 6px 10px;
    border-radius: 9px;
    background: var(--surface);
    border: 1px solid var(--border);
    font-size: 12px;
    color: var(--muted);
    transition: border-color 0.14s, background 0.14s, color 0.14s;
  }

  .voice-chip:hover {
    border-color: rgba(var(--accent-rgb), 0.55);
    color: var(--text);
  }

  .voice-chip.active {
    background: rgba(var(--accent-rgb), 0.18);
    border-color: var(--accent);
    color: #fff;
  }

  .voice-name {
    font-weight: 500;
    max-width: 170px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .voice-kind {
    font-size: 10px;
    font-weight: 700;
    padding: 1px 5px;
    border-radius: 4px;
    background: rgba(255, 255, 255, 0.08);
    color: #d6dcf0;
  }

  .voice-cnt {
    font-size: 11px;
    opacity: 0.75;
  }

  .ep-toolbar {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .ep-toolbar-left {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }

  .ep-section-title {
    font-size: 13.5px;
    font-weight: 700;
    color: var(--text);
  }

  .ep-ranges {
    display: flex;
    flex-shrink: 0;
    gap: 6px;
    overflow-x: auto;
    scrollbar-width: none;
    -webkit-overflow-scrolling: touch;
  }

  .ep-ranges::-webkit-scrollbar {
    display: none;
  }

  .range-pill,
  .sort-pill {
    flex-shrink: 0;
  }

  .episodes {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(230px, 1fr));
    gap: 8px;
    max-height: 290px;
    overflow-y: auto;
  }

  .ep-row {
    position: relative;
    overflow: hidden;
    display: flex;
    align-items: center;
    gap: 6px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: 9px;
    padding: 7px 9px;
    transition: border-color 0.14s, background 0.14s;
  }

  .ep-row.watched {
    opacity: 0.68;
  }

  .ep-row.current {
    border-color: rgba(var(--accent-rgb), 0.78);
    background: rgba(var(--accent-rgb), 0.12);
  }

  .ep-play {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 2px;
    text-align: left;
    overflow: hidden;
  }

  .ep-num-row {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .ep-num {
    font-size: 13px;
    font-weight: 600;
  }

  .ep-tag {
    font-size: 10px;
    font-weight: 700;
    padding: 1px 6px;
    border-radius: 999px;
  }

  .ep-tag.current {
    background: var(--accent);
    color: #fff;
  }

  .ep-tag.watched {
    background: rgba(34, 197, 94, 0.18);
    color: #4ade80;
  }

  .ep-title {
    font-size: 11.5px;
    line-height: 1.35;
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .ep-progress {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 3px;
    background: rgba(255, 255, 255, 0.16);
  }

  .ep-fill {
    height: 100%;
    background: var(--accent);
  }

  .loading-box,
  .no-sources {
    padding: 40px 20px;
    text-align: center;
    color: var(--muted);
  }

  .toast {
    font-size: 12.5px;
    color: var(--success);
  }

  @media (max-width: 768px) {
    .modal-backdrop {
      padding: 0;
    }

    .modal {
      width: 100%;
      height: 100dvh;
      max-height: 100dvh;
      border-radius: 0;
      border: none;
      padding: 0 calc(14px + env(safe-area-inset-right)) calc(24px + env(safe-area-inset-bottom)) calc(14px + env(safe-area-inset-left));
    }

    .close-btn {
      display: none;
    }

    .mobile-top-bar {
      position: sticky;
      top: 0;
      z-index: 8;
      display: flex;
      align-items: center;
      gap: 10px;
      margin: 0 calc(-14px - env(safe-area-inset-right)) 0 calc(-14px - env(safe-area-inset-left));
      padding: calc(10px + env(safe-area-inset-top)) calc(14px + env(safe-area-inset-right)) 10px calc(14px + env(safe-area-inset-left));
      background: rgba(17, 20, 32, 0.96);
      border-bottom: 1px solid rgba(255, 255, 255, 0.08);
    }

    .mobile-back-btn {
      flex-shrink: 0;
      min-height: 36px;
    }

    .mobile-top-title {
      font-size: 14px;
      font-weight: 700;
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }

    .header-wrap {
      margin: 0 calc(-14px - env(safe-area-inset-right)) 0 calc(-14px - env(safe-area-inset-left));
      padding: 16px 14px 12px;
    }

    .header {
      flex-direction: column;
      align-items: center;
      text-align: center;
      gap: 12px;
    }

    .cover {
      width: 136px;
      height: 196px;
    }

    h2 {
      padding-right: 0;
      font-size: 18px;
    }

    .chips,
    .actions-row {
      justify-content: center;
    }

    .actions-row .btn,
    .select-box {
      min-height: 40px;
    }

    .voice-search {
      max-width: none;
      width: 100%;
      min-height: 38px;
    }

    .voice-tools {
      margin-left: 0;
      width: 100%;
    }

    .voice-list {
      flex-wrap: nowrap;
      overflow-x: auto;
      max-height: none;
      padding-bottom: 2px;
      scrollbar-width: none;
      -webkit-overflow-scrolling: touch;
    }

    .voice-list::-webkit-scrollbar {
      display: none;
    }

    .voice-chip {
      flex-shrink: 0;
      min-height: 38px;
    }

    .range-pill,
    .sort-pill {
      min-height: 36px;
      padding: 6px 12px;
    }

    .episodes {
      grid-template-columns: 1fr;
      max-height: none;
      overflow-y: visible;
      flex-shrink: 0;
    }

    .ep-row {
      min-height: 50px;
    }
  }

  :global(html.is-android) .modal-backdrop {
    padding: 0;
  }

  :global(html.is-android) .modal {
    width: 100%;
    height: 100dvh;
    max-height: 100dvh;
    border-radius: 0;
    border: none;
    padding: 0 calc(14px + env(safe-area-inset-right)) calc(24px + env(safe-area-inset-bottom)) calc(14px + env(safe-area-inset-left));
  }

  :global(html.is-android) .close-btn {
    display: none;
  }

  :global(html.is-android) .mobile-top-bar {
    position: sticky;
    top: 0;
    z-index: 8;
    display: flex;
    align-items: center;
    gap: 10px;
    margin: 0 calc(-14px - env(safe-area-inset-right)) 0 calc(-14px - env(safe-area-inset-left));
    padding: calc(10px + env(safe-area-inset-top)) calc(14px + env(safe-area-inset-right)) 10px calc(14px + env(safe-area-inset-left));
    background: rgba(17, 20, 32, 0.96);
    border-bottom: 1px solid rgba(255, 255, 255, 0.08);
  }

  :global(html.is-android) .mobile-back-btn {
    flex-shrink: 0;
    min-height: 36px;
  }

  :global(html.is-android) .mobile-top-title {
    font-size: 14px;
    font-weight: 700;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  :global(html.is-android) .header-wrap {
    margin: 0 calc(-14px - env(safe-area-inset-right)) 0 calc(-14px - env(safe-area-inset-left));
    padding: 16px 14px 12px;
  }

  :global(html.is-android) .select-box {
    min-height: 40px;
  }

  :global(html.is-android) .voice-search {
    max-width: none;
    width: 100%;
    min-height: 40px;
  }

  :global(html.is-android) .voice-tools {
    margin-left: 0;
    width: 100%;
  }

  :global(html.is-android) .voice-list {
    flex-wrap: nowrap;
    overflow-x: auto;
    max-height: none;
    padding-bottom: 2px;
    scrollbar-width: none;
    -webkit-overflow-scrolling: touch;
  }

  :global(html.is-android) .voice-chip {
    flex-shrink: 0;
    min-height: 38px;
  }

  :global(html.is-android) .range-pill,
  :global(html.is-android) .sort-pill {
    min-height: 36px;
    padding: 6px 12px;
  }

  :global(html.is-android) .ep-row {
    min-height: 50px;
  }

  :global(html.is-android) .episodes {
    max-height: none;
    overflow-y: visible;
    flex-shrink: 0;
    grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
  }

  .tv-status-pills,
  .tv-quality-pills {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
  }

  /* ================= Google TV 10-foot Modal ================= */
  :global(html.is-tv) .modal-backdrop {
    padding: 24px 36px;
    background: rgba(5, 7, 12, 0.92);
  }

  :global(html.is-tv) .modal {
    width: min(1160px, 100%);
    height: auto;
    max-height: calc(100vh - 48px);
    border-radius: 18px;
    border: 1px solid rgba(255, 255, 255, 0.14);
    padding: 28px 32px 32px;
    gap: 20px;
  }

  :global(html.is-tv) .mobile-top-bar {
    display: none;
  }

  :global(html.is-tv) .close-btn {
    display: grid;
    place-items: center;
    top: 18px;
    right: 18px;
    width: 44px;
    height: 44px;
    font-size: 18px;
    border-radius: 12px;
  }

  :global(html.is-tv) .header-wrap {
    margin: -28px -32px 0;
    padding: 28px 32px 20px;
  }

  :global(html.is-tv) .cover {
    width: 174px;
    height: 248px;
    border-radius: 14px;
  }

  :global(html.is-tv) h2 {
    font-size: 26px;
    padding-right: 52px;
  }

  :global(html.is-tv) .sub {
    font-size: 15px;
  }

  :global(html.is-tv) .synopsis {
    font-size: 15px;
    line-height: 1.5;
  }

  :global(html.is-tv) .voice-list {
    flex-wrap: wrap;
    overflow: visible;
    gap: 10px;
  }

  :global(html.is-tv) .voice-chip {
    min-height: 44px;
    padding: 8px 14px;
    font-size: 14.5px;
    border-radius: 10px;
  }

  :global(html.is-tv) .episodes {
    max-height: none;
    overflow-y: visible;
    grid-template-columns: repeat(auto-fill, minmax(225px, 1fr));
    gap: 12px;
  }

  :global(html.is-tv) .ep-row {
    min-height: 60px;
    border-radius: 12px;
  }

  :global(html.is-tv) .ep-num {
    font-size: 15px;
    font-weight: 700;
  }

  :global(html.is-tv) .ep-title {
    font-size: 13.5px;
  }

  :global(html.is-tv) .ep-dl {
    min-width: 44px;
  }
</style>
