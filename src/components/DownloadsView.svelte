<script lang="ts">
  import { api } from "../lib/api";
  import { getDict } from "../lib/i18n";
  import type { DownloadTask, Lang } from "../lib/types";

  interface Props {
    downloads: DownloadTask[];
    lang: Lang;
    onRefresh: () => void;
    onPlayOffline: (task: DownloadTask) => void;
  }

  let { downloads, lang, onRefresh, onPlayOffline }: Props = $props();
  const t = $derived(getDict(lang));

  function formatBytes(bytes: number): string {
    if (!bytes) return `0 ${t.mb}`;
    return `${(bytes / (1024 * 1024)).toFixed(1)} ${t.mb}`;
  }

  async function cancelTask(id: string) {
    await api.cancelDownload(id);
    onRefresh();
  }

  async function deleteTask(id: string, deleteFile: boolean) {
    await api.deleteDownload(id, deleteFile);
    onRefresh();
  }
</script>

<div class="page-view downloads-view">
  <div class="head">
    <h2>{t.downloadsTitle}</h2>
    <button class="btn sm" data-tv-autofocus={downloads.length === 0 ? "" : undefined} onclick={onRefresh}>{t.refreshBtn}</button>
  </div>

  {#if downloads.length === 0}
    <div class="empty">{t.downloadsEmpty}</div>
  {:else}
    <div class="list">
      {#each downloads as d, idx (d.id)}
        <div class="row">
          <div class="meta">
            <div class="title">{d.animeTitle} · {t.episodeWord} {d.episodeNum}</div>
            <div class="sub">
              {d.voiceoverName} · {d.quality} · {d.status.toUpperCase()} · {formatBytes(d.bytesDownloaded)}
            </div>
            {#if d.errorMessage}
              <div class="err">{d.errorMessage}</div>
            {/if}
            {#if d.status === "downloading" || d.status === "queued"}
              <div class="bar"><div class="fill" style="width: {Math.min(100, d.progressPct)}%"></div></div>
            {/if}
          </div>

          <div class="actions">
            {#if d.status === "completed"}
              <button
                class="btn primary sm"
                data-tv-autofocus={idx === 0 ? "" : undefined}
                onclick={() => onPlayOffline(d)}
              >
                {t.watchBtn}
              </button>
              <button class="btn sm" onclick={() => deleteTask(d.id, true)} title={t.deleteFileTitle}>
                🗑
              </button>
            {:else if d.status === "downloading" || d.status === "queued"}
              <button class="btn sm" onclick={() => cancelTask(d.id)}>{t.cancelBtn}</button>
            {:else}
              <button class="btn sm" onclick={() => deleteTask(d.id, false)}>{t.removeBtn}</button>
            {/if}
          </div>
        </div>
      {/each}
    </div>
  {/if}
</div>

<style>
  .downloads-view {
    gap: 16px;
  }

  .head {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }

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
    justify-content: space-between;
    align-items: center;
    gap: 14px;
    padding: 12px 14px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 10px;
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

  .err {
    font-size: 12px;
    color: #fda4af;
  }

  .bar {
    height: 5px;
    background: var(--surface-2);
    border-radius: 999px;
    overflow: hidden;
    margin-top: 4px;
  }

  .fill {
    height: 100%;
    background: var(--accent);
    transition: width 0.25s;
  }

  .actions {
    display: flex;
    gap: 8px;
  }

  .empty {
    padding: 48px 0;
    text-align: center;
    color: var(--muted);
  }

  @media (max-width: 768px) {
    .row {
      flex-wrap: wrap;
      gap: 10px;
    }

    .meta {
      min-width: 0;
      flex: 1 1 200px;
    }

    .actions {
      width: 100%;
      justify-content: flex-end;
    }
  }

  :global(html.is-android) .row {
    flex-wrap: wrap;
    gap: 10px;
  }

  :global(html.is-android) .meta {
    min-width: 0;
    flex: 1 1 200px;
  }

  :global(html.is-android) .actions {
    width: 100%;
    justify-content: flex-end;
  }

  /* ================= Google TV Downloads ================= */
  :global(html.is-tv) h2 {
    font-size: 24px;
  }

  :global(html.is-tv) .list {
    gap: 14px;
  }

  :global(html.is-tv) .row {
    flex-wrap: nowrap;
    padding: 16px 20px;
    gap: 18px;
    border-radius: 14px;
  }

  :global(html.is-tv) .actions {
    width: auto;
    gap: 10px;
  }

  :global(html.is-tv) .title {
    font-size: 17px;
  }

  :global(html.is-tv) .sub {
    font-size: 14px;
  }
</style>
