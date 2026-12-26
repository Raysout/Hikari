<script lang="ts">
  import { onMount } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { getDict } from "../lib/i18n";
  import type { Lang, MediaMode } from "../lib/types";

  interface Props {
    query: string;
    lang: Lang;
    mediaMode: MediaMode;
    onMediaModeChange: (mode: MediaMode) => void;
    onToggleLang: () => void;
    onSearchSubmit: (q: string) => void;
  }

  let {
    query = $bindable(),
    lang,
    mediaMode,
    onMediaModeChange,
    onToggleLang,
    onSearchSubmit,
  }: Props = $props();
  let maximized = $state(false);
  const appWindow = getCurrentWindow();
  const t = $derived(getDict(lang));

  async function syncMaximized() {
    maximized = await appWindow.isMaximized().catch(() => false);
  }

  async function toggleMaximize() {
    await appWindow.toggleMaximize();
    await syncMaximized();
  }

  function submit(e: Event) {
    e.preventDefault();
    onSearchSubmit(query);
  }

  onMount(() => {
    syncMaximized();
  });
</script>

<header class="titlebar" data-tauri-drag-region>
  <div class="tb-left" data-tauri-drag-region>
    <img class="tb-icon" src="/icon.svg" alt="" data-tauri-drag-region />
    <span class="tb-title" data-tauri-drag-region>Hikari</span>
    <div class="mode-switch">
      <button
        class="mode-btn {mediaMode === 'anime' ? 'active' : ''}"
        onclick={() => onMediaModeChange("anime")}
      >
        {t.modeAnime}
      </button>
      <button
        class="mode-btn {mediaMode === 'manga' ? 'active' : ''}"
        onclick={() => onMediaModeChange("manga")}
      >
        {t.modeManga}
      </button>
    </div>
  </div>

  <form class="tb-search" onsubmit={submit}>
    <svg class="search-ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
      <circle cx="11" cy="11" r="7" />
      <path d="m20 20-3.5-3.5" />
    </svg>
    <input
      type="text"
      bind:value={query}
      placeholder={mediaMode === "manga" ? t.mangaQuickSearch : t.quickSearch}
    />
    {#if query}
      <button
        type="button"
        class="clear-btn"
        onclick={() => {
          query = "";
          onSearchSubmit("");
        }}
        title={t.clear}
      >
        ✕
      </button>
    {/if}
  </form>

  <div class="tb-right">
    <button
      class="lang-btn"
      onclick={onToggleLang}
      title="RU / EN"
    >
      <span class={lang === "ru" ? "active" : ""}>RU</span>
      <span class="sep">/</span>
      <span class={lang === "en" ? "active" : ""}>EN</span>
    </button>

    <div class="tb-controls">
      <button class="win-btn" onclick={() => appWindow.minimize()} title={t.minimize} aria-label={t.minimize}>
        <svg viewBox="0 0 12 12"><rect x="2" y="5.5" width="8" height="1.2" fill="currentColor" /></svg>
      </button>
      <button class="win-btn" onclick={toggleMaximize} title={maximized ? t.restore : t.maximize} aria-label={t.maximize}>
        <svg viewBox="0 0 12 12">
          <rect x="2.2" y="2.2" width="7.6" height="7.6" fill="none" stroke="currentColor" stroke-width="1.2" />
        </svg>
      </button>
      <button class="win-btn close" onclick={() => appWindow.close()} title={t.close} aria-label={t.close}>
        <svg viewBox="0 0 12 12">
          <path d="M2.5 2.5 L9.5 9.5 M9.5 2.5 L2.5 9.5" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" />
        </svg>
      </button>
    </div>
  </div>
</header>

<style>
  .titlebar {
    height: 44px;
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
    padding: 0 8px 0 16px;
    background: linear-gradient(180deg, #131622 0%, #0f111b 100%);
    border-bottom: 1px solid var(--border);
  }

  .tb-left {
    display: flex;
    align-items: center;
    gap: 9px;
    min-width: 140px;
  }

  .tb-icon {
    width: 17px;
    height: 17px;
    border-radius: 4px;
    flex-shrink: 0;
    box-shadow: 0 0 8px rgba(var(--accent-rgb), 0.45);
  }

  .tb-title {
    font-size: 14.5px;
    font-weight: 700;
    letter-spacing: 0.2px;
  }

  .mode-switch {
    display: inline-flex;
    align-items: center;
    padding: 2px;
    margin-left: 8px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.05);
    border: 1px solid rgba(255, 255, 255, 0.09);
  }

  .mode-btn {
    height: 22px;
    padding: 0 10px;
    border-radius: 999px;
    font-size: 11.5px;
    font-weight: 600;
    color: var(--muted);
    transition: background 0.15s, color 0.15s;
  }

  .mode-btn.active {
    background: var(--accent);
    color: #fff;
  }

  .tb-search {
    flex: 1;
    max-width: 440px;
    position: relative;
    display: flex;
    align-items: center;
  }

  .search-ico {
    position: absolute;
    left: 11px;
    width: 14px;
    height: 14px;
    color: var(--muted);
    pointer-events: none;
  }

  .tb-search input {
    width: 100%;
    height: 30px;
    padding: 0 28px 0 32px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.05);
    border: 1px solid rgba(255, 255, 255, 0.09);
    font-size: 12.5px;
    outline: none;
    transition: border-color 0.15s, background 0.15s;
  }

  .tb-search input:focus {
    background: rgba(255, 255, 255, 0.08);
    border-color: rgba(var(--accent-rgb), 0.65);
  }

  .clear-btn {
    position: absolute;
    right: 8px;
    font-size: 11px;
    color: var(--muted);
    padding: 2px 5px;
  }

  .clear-btn:hover {
    color: #fff;
  }

  .tb-right {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .lang-btn {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 26px;
    padding: 0 9px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.05);
    border: 1px solid rgba(255, 255, 255, 0.1);
    font-size: 11px;
    font-weight: 600;
    color: var(--muted);
    transition: border-color 0.15s, background 0.15s;
  }

  .lang-btn:hover {
    border-color: rgba(var(--accent-rgb), 0.55);
    background: rgba(255, 255, 255, 0.08);
  }

  .lang-btn .active {
    color: var(--accent-hover);
  }

  .lang-btn .sep {
    opacity: 0.4;
  }

  .tb-controls {
    display: flex;
    align-items: center;
    gap: 2px;
  }

  .win-btn {
    width: 34px;
    height: 30px;
    border-radius: 7px;
    display: grid;
    place-items: center;
    color: var(--muted);
    transition: background 0.12s, color 0.12s;
  }

  .win-btn svg {
    width: 12px;
    height: 12px;
  }

  .win-btn:hover {
    background: rgba(255, 255, 255, 0.08);
    color: #fff;
  }

  .win-btn.close:hover {
    background: #e11d48;
    color: #fff;
  }
</style>
