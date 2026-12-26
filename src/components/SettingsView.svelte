<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { api } from "../lib/api";
  import { getDict } from "../lib/i18n";
  import { isAndroidPlatform } from "../lib/player";
  import { setTvModeOverride } from "../lib/tvNav";
  import { ACCENT_PRESETS, applyAccentPreset, getStoredAccent, type AccentId } from "../lib/theme";
  import { getDiscordRpcConfig, saveDiscordRpcConfig, type DiscordRpcConfig } from "../lib/discord";
  import type { AppSettings, ProviderConfig, ShikimoriAuthInfo } from "../lib/types";

  interface Props {
    settings: AppSettings;
    tvMode?: boolean;
    onSettingsSaved: (s: AppSettings) => void;
  }

  let { settings, tvMode = false, onSettingsSaved }: Props = $props();

  let localSettings = $state<AppSettings>(untrack(() => ({ ...settings })));
  let providers = $state<ProviderConfig[]>([]);
  let mangaProviders = $state<ProviderConfig[]>([]);
  let shikiAuth = $state<ShikimoriAuthInfo | null>(null);
  let savedToast = $state<string | null>(null);
  let activeAccent = $state<AccentId>(getStoredAccent());
  let discordCfg = $state<DiscordRpcConfig>(getDiscordRpcConfig());
  const t = $derived(getDict(localSettings.language));

  function saveDiscordRpc() {
    discordCfg = saveDiscordRpcConfig(discordCfg);
    savedToast = t.discordSavedToast;
    setTimeout(() => (savedToast = null), 2200);
  }

  function pickAccent(id: AccentId) {
    activeAccent = applyAccentPreset(id, true);
  }

  function accentName(id: AccentId): string {
    switch (id) {
      case "rose":
        return t.accentRose;
      case "violet":
        return t.accentViolet;
      case "sky":
        return t.accentSky;
      case "emerald":
        return t.accentEmerald;
      case "amber":
        return t.accentAmber;
    }
  }

  $effect(() => {
    localSettings.language = settings.language;
    localSettings.titleLanguage = settings.titleLanguage;
  });

  let shikiClientId = $state("");
  let shikiClientSecret = $state("");
  let shikiRedirectUri = $state("urn:ietf:wg:oauth:2.0:oob");
  let shikiCode = $state("");
  let shikiAuthUrl = $state("");

  onMount(async () => {
    const [p, mp, auth] = await Promise.all([
      api.listProviders(),
      api.listMangaProviders(),
      api.getShikiAuth(),
    ]);
    providers = p;
    mangaProviders = mp;
    shikiAuth = auth;
  });

  async function saveGeneral() {
    await api.saveSettings(localSettings);
    onSettingsSaved(localSettings);
    savedToast = t.settingsSavedToast;
    setTimeout(() => (savedToast = null), 2200);
  }

  async function saveProvider(p: ProviderConfig) {
    await api.saveProvider(p);
    savedToast = `${p.displayName} ${t.providerSavedToast}`;
    setTimeout(() => (savedToast = null), 2200);
  }

  async function saveMangaProvider(p: ProviderConfig) {
    await api.saveMangaProvider(p);
    savedToast = `${p.displayName} ${t.providerSavedToast}`;
    setTimeout(() => (savedToast = null), 2200);
  }

  async function generateShikiLink() {
    if (!shikiClientId.trim()) return;
    shikiAuthUrl = await api.buildShikiAuthUrl(shikiClientId.trim(), shikiRedirectUri.trim());
  }

  async function connectShiki() {
    shikiAuth = await api.completeShikiAuth({
      clientId: shikiClientId.trim(),
      clientSecret: shikiClientSecret.trim(),
      code: shikiCode.trim(),
      redirectUri: shikiRedirectUri.trim(),
    });
    shikiCode = "";
  }

  async function disconnectShiki() {
    await api.logoutShiki();
    shikiAuth = null;
  }
</script>

<div class="page-view settings-view">
  <h2>{t.settingsTitle}</h2>

  {#if savedToast}
    <div class="toast">{savedToast}</div>
  {/if}

  <section class="panel">
    <h3>{t.appearanceSection}</h3>
    <div class="accent-label">{t.accentColorLabel}</div>
    <div class="accent-row">
      {#each ACCENT_PRESETS as preset (preset.id)}
        <button
          type="button"
          class="accent-chip {activeAccent === preset.id ? 'active' : ''}"
          style="--swatch: {preset.hex}; --swatch-rgb: {preset.rgb};"
          onclick={() => pickAccent(preset.id)}
        >
          <span class="swatch"></span>
          <span>{accentName(preset.id)}</span>
        </button>
      {/each}
    </div>
  </section>

  <section class="panel">
    <h3>{t.tvModeSection}</h3>
    <label class="toggle">
      <input
        type="checkbox"
        checked={tvMode}
        onchange={(e) => setTvModeOverride((e.currentTarget as HTMLInputElement).checked)}
      />
      <span>{t.tvModeLabel}</span>
    </label>
    <div class="hint">{t.tvModeAutoNote}</div>
  </section>

  <section class="panel">
    <h3>{t.languageSection}</h3>
    <div class="grid-form">
      {#if tvMode}
        <div class="tv-choice-group">
          <span class="tv-choice-label">{t.uiLangLabel}</span>
          <div class="row-gap">
            <button
              type="button"
              class="pill {localSettings.language === 'ru' ? 'active' : ''}"
              onclick={() => {
                localSettings.language = "ru";
                saveGeneral();
              }}
            >
              Русский
            </button>
            <button
              type="button"
              class="pill {localSettings.language === 'en' ? 'active' : ''}"
              onclick={() => {
                localSettings.language = "en";
                saveGeneral();
              }}
            >
              English
            </button>
          </div>
        </div>
        <div class="tv-choice-group">
          <span class="tv-choice-label">{t.titleLangLabel}</span>
          <div class="row-gap">
            <button
              type="button"
              class="pill {localSettings.titleLanguage === 'ru' ? 'active' : ''}"
              onclick={() => {
                localSettings.titleLanguage = "ru";
                saveGeneral();
              }}
            >
              {t.titleLangRu}
            </button>
            <button
              type="button"
              class="pill {localSettings.titleLanguage === 'en' ? 'active' : ''}"
              onclick={() => {
                localSettings.titleLanguage = "en";
                saveGeneral();
              }}
            >
              {t.titleLangEn}
            </button>
          </div>
        </div>
      {:else}
        <label>
          <span>{t.uiLangLabel}</span>
          <select class="inp" bind:value={localSettings.language} onchange={saveGeneral}>
            <option value="ru">Русский</option>
            <option value="en">English</option>
          </select>
        </label>
        <label>
          <span>{t.titleLangLabel}</span>
          <select class="inp" bind:value={localSettings.titleLanguage} onchange={saveGeneral}>
            <option value="ru">{t.titleLangRu}</option>
            <option value="en">{t.titleLangEn}</option>
          </select>
        </label>
      {/if}
    </div>
  </section>

  <section class="panel">
    <h3>{t.sourcesSection}</h3>
    <div class="providers">
      {#each providers as p (p.providerId)}
        <div class="prov-row">
          <label class="toggle">
            <input type="checkbox" bind:checked={p.enabled} onchange={() => saveProvider(p)} />
            <span>{p.displayName}</span>
          </label>
          <input
            class="inp small"
            type="number"
            bind:value={p.priority}
            onchange={() => saveProvider(p)}
            title={t.priorityTitle}
          />
          <input
            class="inp"
            type="text"
            placeholder={t.mirrorPlaceholder}
            bind:value={p.baseUrl}
            onchange={() => saveProvider(p)}
          />
          {#if p.providerId === "kodik"}
            <input
              class="inp"
              type="password"
              placeholder={t.kodikTokenPlaceholder}
              bind:value={p.apiToken}
              onchange={() => saveProvider(p)}
            />
          {/if}
        </div>
      {/each}
    </div>
  </section>

  {#if !tvMode}
    <section class="panel">
      <h3>{t.mangaProvidersSection}</h3>
      <div class="providers">
        {#each mangaProviders as p (p.providerId)}
          <div class="prov-row">
            <label class="toggle">
              <input type="checkbox" bind:checked={p.enabled} onchange={() => saveMangaProvider(p)} />
              <span>{p.displayName}</span>
            </label>
            <input
              class="inp small"
              type="number"
              bind:value={p.priority}
              onchange={() => saveMangaProvider(p)}
              title={t.priorityTitle}
            />
            <input
              class="inp"
              type="text"
              placeholder={t.mirrorPlaceholder}
              bind:value={p.baseUrl}
              onchange={() => saveMangaProvider(p)}
            />
          </div>
        {/each}
      </div>
    </section>
  {/if}

  <section class="panel">
    <h3>{t.playerRamSection}</h3>
    <div class="grid-form">
      <label>
        <span>{t.ramBufferLabel}: {localSettings.mpvCacheMb} {t.mb}</span>
        <input type="range" min="32" max="256" step="16" bind:value={localSettings.mpvCacheMb} />
      </label>
      {#if !isAndroidPlatform && !tvMode}
        <label>
          <span>{t.hwdecLabel}</span>
          <select class="inp" bind:value={localSettings.hwdec}>
            <option value="auto-safe">{t.hwdecAuto}</option>
            <option value="d3d11va">d3d11va (Windows)</option>
            <option value="dxva2">dxva2</option>
            <option value="no">{t.hwdecNone}</option>
          </select>
        </label>
      {/if}
      <label>
        <span>{t.downloadDirLabel}</span>
        <input class="inp" type="text" bind:value={localSettings.downloadDir} />
      </label>
      <label>
        <span>{t.maxDownloadsLabel}</span>
        <input class="inp small" type="number" min="1" max="5" bind:value={localSettings.maxConcurrentDownloads} />
      </label>
      <label class="toggle">
        <input type="checkbox" bind:checked={localSettings.autoSkipOpening} />
        <span>{t.autoSkipLabel}</span>
      </label>
    </div>
    <div>
      <button class="btn primary" onclick={saveGeneral}>{t.savePlayerBtn}</button>
    </div>
  </section>

  {#if !isAndroidPlatform && !tvMode}
    <section class="panel">
      <h3>{t.discordSection}</h3>
      <div class="grid-form">
        <label class="toggle">
          <input type="checkbox" bind:checked={discordCfg.enabled} onchange={saveDiscordRpc} />
          <span>{t.discordEnableLabel}</span>
        </label>
        <label>
          <span>{t.discordClientIdLabel}</span>
          <input
            class="inp"
            type="text"
            placeholder={t.discordClientIdPlaceholder}
            bind:value={discordCfg.clientId}
          />
        </label>
        <label>
          <span>{t.discordDefaultImageLabel}</span>
          <input
            class="inp"
            type="text"
            placeholder={t.discordDefaultImagePlaceholder}
            bind:value={discordCfg.defaultImage}
          />
        </label>
        <div class="hint">{t.discordHint}</div>
        <div class="row-gap">
          <button class="btn primary sm" onclick={saveDiscordRpc}>{t.discordSaveBtn}</button>
          <a
            class="link"
            href="https://discord.com/developers/applications"
            target="_blank"
            rel="noreferrer"
          >
            {t.discordPortalLink}
          </a>
        </div>
        <label>
          <span>{t.discordActivityModeLabel}</span>
          <select class="inp" bind:value={discordCfg.activityMode} onchange={saveDiscordRpc}>
            <option value="watching">{t.discordModeWatching}</option>
            <option value="playing">{t.discordModePlaying}</option>
          </select>
        </label>
        <label class="toggle">
          <input
            type="checkbox"
            bind:checked={discordCfg.privacyHideTitle}
            onchange={saveDiscordRpc}
          />
          <span>{t.discordPrivacyLabel}</span>
        </label>
      </div>
    </section>

    <section class="panel">
      <h3>{t.hotkeysSection}</h3>
      <ul class="hotkeys">
        <li><code>Alt + Shift + P</code> — {t.hkPip}</li>
        <li><code>Alt + Shift + C</code> — {t.hkClick}</li>
        <li><code>Alt + Shift + Space</code> — {t.hkPlay}</li>
      </ul>
    </section>
  {/if}

  <section class="panel">
    <h3>{t.shikiSection}</h3>
    {#if shikiAuth}
      <div class="shiki-user">
        <span>{t.shikiConnected} <strong>{shikiAuth.nickname ?? t.shikiUserFallback}</strong></span>
        <button class="btn sm" onclick={disconnectShiki}>{t.logoutBtn}</button>
      </div>
    {:else}
      <div class="grid-form">
        <input class="inp" placeholder={t.shikiClientIdPlaceholder} bind:value={shikiClientId} />
        <input class="inp" type="password" placeholder={t.shikiSecretPlaceholder} bind:value={shikiClientSecret} />
        <input class="inp" placeholder="Redirect URI" bind:value={shikiRedirectUri} />
        <div class="row-gap">
          <button class="btn sm" onclick={generateShikiLink}>{t.shikiGetLinkBtn}</button>
          {#if shikiAuthUrl && !tvMode}
            <a class="link" href={shikiAuthUrl} target="_blank" rel="noreferrer">{t.shikiOpenAuth}</a>
          {/if}
        </div>
        {#if shikiAuthUrl && tvMode}
          <div class="tv-shiki-box">
            <div class="hint">{t.tvShikiHint}</div>
            <div class="tv-shiki-url">{shikiAuthUrl}</div>
          </div>
        {/if}
        <div class="row-gap">
          <input class="inp" placeholder={t.shikiCodePlaceholder} bind:value={shikiCode} />
          <button class="btn primary sm" onclick={connectShiki}>{t.connectBtn}</button>
        </div>
      </div>
    {/if}
  </section>
</div>

<style>
  .settings-view {
    padding-bottom: 36px;
    gap: 16px;
  }

  h2 {
    margin: 0;
    font-size: 19px;
  }

  h3 {
    margin: 0 0 10px;
    font-size: 14.5px;
    color: #e4e7f2;
  }

  .panel {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 12px;
    padding: 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .accent-label {
    font-size: 13px;
    color: var(--muted);
  }

  .accent-row {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
  }

  .accent-chip {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 7px 12px;
    border-radius: 999px;
    background: var(--bg);
    border: 1px solid var(--border);
    font-size: 12.5px;
    color: var(--muted);
    transition: border-color 0.15s, background 0.15s, color 0.15s;
  }

  .accent-chip:hover {
    border-color: rgba(var(--swatch-rgb), 0.7);
    color: var(--text);
  }

  .accent-chip.active {
    background: rgba(var(--swatch-rgb), 0.16);
    border-color: var(--swatch);
    color: #fff;
    font-weight: 600;
  }

  .accent-chip .swatch {
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: var(--swatch);
    box-shadow: 0 0 8px rgba(var(--swatch-rgb), 0.7);
    flex-shrink: 0;
  }

  .providers {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .prov-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px;
  }

  .toggle {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-width: 210px;
    font-size: 13.5px;
    cursor: pointer;
  }

  .grid-form {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .grid-form label {
    display: flex;
    flex-direction: column;
    gap: 5px;
    font-size: 13px;
    color: var(--muted);
  }

  .grid-form label.toggle {
    flex-direction: row;
    color: var(--text);
  }

  .inp {
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: 8px;
    padding: 7px 10px;
    font-size: 13px;
    min-width: 220px;
  }

  .inp.small {
    min-width: 72px;
    width: 72px;
  }

  .hotkeys {
    margin: 0;
    padding-left: 18px;
    font-size: 13px;
    color: var(--muted);
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  code {
    background: var(--surface-2);
    padding: 2px 6px;
    border-radius: 5px;
    color: #fff;
  }

  .row-gap,
  .shiki-user {
    display: flex;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
  }

  .link {
    color: var(--accent-hover);
    font-size: 13px;
  }

  .hint {
    font-size: 12px;
    line-height: 1.45;
    color: var(--muted);
  }

  .toast {
    padding: 8px 14px;
    border-radius: 8px;
    background: rgba(34, 197, 94, 0.16);
    border: 1px solid rgba(34, 197, 94, 0.4);
    font-size: 13px;
  }

  @media (max-width: 768px) {
    .accent-chip {
      min-height: 40px;
      padding: 8px 14px;
    }

    .prov-row {
      padding: 10px 12px;
      border-radius: 10px;
      background: rgba(255, 255, 255, 0.025);
      border: 1px solid rgba(255, 255, 255, 0.05);
    }

    .toggle {
      min-width: 0;
      flex: 1 1 auto;
    }

    .inp:not(.small) {
      min-width: 0;
      width: 100%;
      flex: 1 1 100%;
    }

    .inp.small {
      flex: 0 0 68px;
      width: 68px;
      min-width: 68px;
    }
  }

  :global(html.is-android) .accent-chip {
    min-height: 40px;
    padding: 8px 14px;
  }

  :global(html.is-android) .prov-row {
    padding: 10px 12px;
    border-radius: 10px;
    background: rgba(255, 255, 255, 0.025);
    border: 1px solid rgba(255, 255, 255, 0.05);
  }

  :global(html.is-android) .inp {
    min-height: 40px;
  }

  :global(html.is-android) .inp:not(.small) {
    min-width: 0;
    width: 100%;
    flex: 1 1 100%;
  }

  :global(html.is-android) .inp.small {
    flex: 0 0 68px;
    width: 68px;
    min-width: 68px;
  }

  :global(html.is-android) .toggle {
    min-width: 0;
    flex: 1 1 auto;
  }

  .tv-choice-group {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .tv-choice-label {
    font-size: 14px;
    color: var(--muted);
  }

  .tv-shiki-box {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 12px 14px;
    border-radius: 10px;
    background: rgba(255, 255, 255, 0.04);
    border: 1px solid var(--border);
  }

  .tv-shiki-url {
    font-size: 12.5px;
    color: var(--accent-hover);
    word-break: break-all;
    user-select: text;
  }

  /* ================= Google TV Settings ================= */
  :global(html.is-tv) h2 {
    font-size: 24px;
  }

  :global(html.is-tv) h3 {
    font-size: 18px;
  }

  :global(html.is-tv) .panel {
    padding: 20px 24px;
    border-radius: 14px;
    gap: 14px;
  }

  :global(html.is-tv) .accent-chip {
    min-height: 44px;
    padding: 10px 16px;
    font-size: 14.5px;
  }

  :global(html.is-tv) .toggle {
    font-size: 15.5px;
    gap: 12px;
  }

  :global(html.is-tv) input[type="checkbox"] {
    width: 22px;
    height: 22px;
    accent-color: var(--accent);
  }

  :global(html.is-tv) .inp {
    min-height: 46px;
    padding: 10px 14px;
    font-size: 15px;
    border-radius: 10px;
  }

  :global(html.is-tv) .hint {
    font-size: 14px;
  }
</style>
