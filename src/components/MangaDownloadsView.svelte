<script lang="ts">
  import { api } from "../lib/api";
  import { getDict } from "../lib/i18n";
  import type { Lang, MangaDownloadTask } from "../lib/types";

  interface Props {
    downloads: MangaDownloadTask[];
    lang: Lang;
    onRefresh: () => void;
    onReadOffline: (task: MangaDownloadTask) => void;
  }

  let { downloads, lang, onRefresh, onReadOffline }: Props = $props();
  const t = $derived(getDict(lang));

  async function cancel(id: string) {
    await api.cancelMangaDownload(id).catch(() => {});
    onRefresh();
  }

  async function remove(id: string, deleteFiles: boolean) {
    await api.deleteMangaDownload(id, deleteFiles).catch(() => {});
    onRefresh();
  }

  function pctOf(d: MangaDownloadTask): number {
    if (d.status === "completed") return 100;
    if (d.pagesTotal <= 0) return 0;
    return Math.min(100, Math.round((d.pagesDownloaded / d.pagesTotal) * 100));
  }
</script>

<div class="page-view dl-view">
  <div class="header">
    <h2>{t.downloadsTitle} · {t.modeManga}</h2>
    <button class="ghost-btn" onclick={onRefresh}>{t.refreshBtn}</button>
  </div>

  {#if downloads.length === 0}
    <div class="empty">{t.mangaDownloadsEmpty}</div>
  {:else}
    <div class="list">
      {#each downloads as task (task.id)}
        <div class="row">
          <div class="info">
            <div class="title">
              {task.mangaTitle} — {t.chShort} {task.chapterLabel}
              {#if task.chapterTitle} ({task.chapterTitle}){/if}
            </div>
            <div class="sub">
              <span>{task.providerId}</span>
              <span>· {task.language.toUpperCase()}</span>
              <span>· {task.pagesDownloaded}/{task.pagesTotal} {t.pageOf.toLowerCase()}</span>
              <span class="st st-{task.status}">{task.status}</span>
            </div>
            {#if task.errorMessage}
              <div class="err">{task.errorMessage}</div>
            {/if}
            <div class="bar">
              <div class="bar-fill" style="width: {pctOf(task)}%"></div>
            </div>
          </div>

          <div class="actions">
            {#if task.status === "completed"}
              <button class="primary-btn" onclick={() => onReadOffline(task)}>
                {t.readOfflineBtn}
              </button>
              <button class="ghost-btn" onclick={() => remove(task.id, true)} title={t.deleteFileTitle}>
                🗑
              </button>
            {:else if task.status === "downloading" || task.status === "queued"}
              <button class="ghost-btn" onclick={() => cancel(task.id)}>{t.cancelBtn}</button>
            {:else}
              <button class="ghost-btn" onclick={() => remove(task.id, true)}>{t.removeBtn}</button>
            {/if}
          </div>
        </div>
      {/each}
    </div>
  {/if}
</div>

<style>
  .dl-view {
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
    justify-content: space-between;
    gap: 14px;
    padding: 12px 14px;
    border-radius: 12px;
    background: var(--surface);
    border: 1px solid var(--border);
  }

  .info {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .title {
    font-weight: 600;
    font-size: 13.5px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .sub {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    font-size: 12px;
    color: var(--muted);
  }

  .st {
    font-weight: 600;
    text-transform: uppercase;
    font-size: 10.5px;
  }

  .st-completed {
    color: #34d399;
  }

  .st-failed {
    color: #fb7185;
  }

  .err {
    font-size: 11.5px;
    color: #fb7185;
  }

  .bar {
    height: 4px;
    border-radius: 99px;
    background: rgba(255, 255, 255, 0.1);
    overflow: hidden;
  }

  .bar-fill {
    height: 100%;
    background: var(--accent);
    transition: width 0.2s ease;
  }

  .actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }

  .primary-btn {
    padding: 7px 14px;
    border-radius: 8px;
    background: var(--accent);
    color: #fff;
    font-weight: 600;
    font-size: 12.5px;
  }

  .ghost-btn {
    padding: 7px 11px;
    border-radius: 8px;
    background: rgba(255, 255, 255, 0.06);
    border: 1px solid var(--border);
    color: var(--text);
    font-size: 12.5px;
  }
</style>
