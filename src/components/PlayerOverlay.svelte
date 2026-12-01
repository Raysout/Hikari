<script lang="ts">
  import { onDestroy, onMount, untrack } from "svelte";
  import { api } from "../lib/api";
  import { syncDiscordWatching } from "../lib/discord";
  import { formatClock, getDict, pickAnimeTitle } from "../lib/i18n";
  import { isAndroidPlatform, playerBackend } from "../lib/player";
  import type {
    AnimeDetails,
    AppSettings,
    EpisodeInfo,
    PipStatus,
    ProviderSourceMatch,
    StreamOption,
    VoiceoverOption,
  } from "../lib/types";

  interface Props {
    details: AnimeDetails;
    initialSource: ProviderSourceMatch;
    initialVoiceover: VoiceoverOption;
    initialEpisode: EpisodeInfo;
    initialQuality: string;
    startSec: number;
    settings: AppSettings;
    onClose: () => void;
    onDownloadCurrent: (stream: StreamOption, ep: EpisodeInfo, voice: VoiceoverOption, src: ProviderSourceMatch) => void;
  }

  let {
    details,
    initialSource,
    initialVoiceover,
    initialEpisode,
    initialQuality,
    startSec,
    settings,
    onClose,
    onDownloadCurrent,
  }: Props = $props();

  let source = $state(untrack(() => initialSource));
  let voiceover = $state(untrack(() => initialVoiceover));
  let episode = $state(untrack(() => initialEpisode));
  let preferredQuality = $state(untrack(() => initialQuality));

  let streams = $state<StreamOption[]>([]);
  let activeStream = $state<StreamOption | null>(null);
  let localPath = $state<string | null>(null);
  let usingLocal = $state(false);

  let paused = $state(false);
  let timePos = $state(untrack(() => startSec));
  let duration = $state(0);
  let volume = $state(90);
  let speed = $state(1.0);
  let loadingStream = $state(true);
  let errorMsg = $state<string | null>(null);

  let pip = $state<PipStatus>({ isPip: false, clickThrough: false });
  let hudVisible = $state(true);
  let hideTimer: number | null = null;
  let saveTimer: number | null = null;
  let unsubs: Array<() => void> = [];
  let autoSkippedOpening = $state(false);
  let androidPip = $state(false);
  let gestureHint = $state<string | null>(null);
  let drawerOpen = $state(false);
  let nextDismissed = $state(false);
  let tapFeedback = $state<{ side: "left" | "right"; label: string } | null>(null);
  let seekHoverPct = $state<number | null>(null);
  let seekHoverSec = $state(0);
  let brightness = 0.7;
  let lastTapTime = 0;
  let lastTapSide: "left" | "right" | "center" = "center";
  let touchStartX = 0;
  let touchStartY = 0;
  let touchStartVal = 0;
  let touchMode: "none" | "brightness" | "volume" = "none";
  let hintTimer: number | null = null;
  let tapTimer: number | null = null;
  const t = $derived(getDict(settings.language));
  const playerTitle = $derived(pickAnimeTitle(details.summary, settings.titleLanguage));

  function showHint(text: string) {
    gestureHint = text;
    if (hintTimer) window.clearTimeout(hintTimer);
    hintTimer = window.setTimeout(() => {
      gestureHint = null;
    }, 900);
  }

  function showTapFeedback(side: "left" | "right", label: string) {
    tapFeedback = { side, label };
    if (tapTimer) window.clearTimeout(tapTimer);
    tapTimer = window.setTimeout(() => {
      tapFeedback = null;
    }, 650);
  }

  function isOverlayUiTarget(target: EventTarget | null): boolean {
    const el = target as HTMLElement | null;
    return Boolean(el?.closest("button, input, select, .ep-drawer, .next-card"));
  }

  function handleTouchStart(e: TouchEvent) {
    if (e.touches.length !== 1 || drawerOpen || isOverlayUiTarget(e.target)) return;
    const touch = e.touches[0];
    touchStartX = touch.clientX;
    touchStartY = touch.clientY;
    touchMode = "none";
    touchStartVal = touchStartX < window.innerWidth / 2 ? brightness : volume;
  }

  function handleTouchMove(e: TouchEvent) {
    if (e.touches.length !== 1 || drawerOpen || isOverlayUiTarget(e.target)) return;
    const touch = e.touches[0];
    const dx = touch.clientX - touchStartX;
    const dy = touchStartY - touch.clientY;
    if (touchMode === "none" && Math.abs(dy) > 18 && Math.abs(dy) > Math.abs(dx)) {
      touchMode = touchStartX < window.innerWidth / 2 ? "brightness" : "volume";
    }
    if (touchMode === "brightness") {
      brightness = Math.max(0.05, Math.min(1, touchStartVal + dy / 220));
      playerBackend.setBrightness(brightness);
      showHint(`☀ ${Math.round(brightness * 100)}%`);
    } else if (touchMode === "volume") {
      const nextVol = Math.max(0, Math.min(100, Math.round(touchStartVal + (dy / 220) * 100)));
      volume = nextVol;
      playerBackend.setVolume(nextVol);
      showHint(`🔊 ${nextVol}%`);
    }
  }

  function handleTouchEnd(e: TouchEvent) {
    if (touchMode !== "none") {
      touchMode = "none";
      return;
    }
    if (isOverlayUiTarget(e.target)) return;
    if (drawerOpen) {
      drawerOpen = false;
      bumpHud();
      return;
    }

    const now = Date.now();
    const w = window.innerWidth || 1;
    const x = e.changedTouches[0]?.clientX ?? w / 2;
    const side: "left" | "right" | "center" = x < w * 0.33 ? "left" : x > w * 0.67 ? "right" : "center";

    if (now - lastTapTime < 280 && side === lastTapSide && side !== "center") {
      const delta = side === "left" ? -10 : 10;
      playerBackend.seekRelative(delta);
      showTapFeedback(side, delta < 0 ? "« 10s" : "10s »");
      lastTapTime = 0;
    } else {
      lastTapTime = now;
      lastTapSide = side;
      hudVisible = !hudVisible;
      if (hudVisible) bumpHud();
    }
  }

  const currentEpIndex = $derived(
    voiceover.episodes.findIndex((e) => Math.abs(e.number - episode.number) < 0.01),
  );
  const nextEpisode = $derived(
    currentEpIndex >= 0 && currentEpIndex + 1 < voiceover.episodes.length
      ? voiceover.episodes[currentEpIndex + 1]
      : null,
  );
  const inOpening = $derived(
    Boolean(
      episode.opening &&
        timePos >= episode.opening.start &&
        timePos < episode.opening.stop - 2,
    ),
  );
  const inEnding = $derived(
    Boolean(
      episode.ending &&
        timePos >= episode.ending.start &&
        timePos < episode.ending.stop - 2,
    ),
  );
  const remainingSec = $derived(duration > 0 ? Math.max(0, duration - timePos) : 0);
  const showNextUp = $derived(
    Boolean(
      !pip.isPip &&
        !androidPip &&
        !loadingStream &&
        !nextDismissed &&
        nextEpisode &&
        duration > 40 &&
        (remainingSec <= 15 || inEnding),
    ),
  );
  const progressPct = $derived(
    duration > 0 ? Math.min(100, Math.max(0, (timePos / duration) * 100)) : 0,
  );
  const openingStyle = $derived(
    duration > 0 && episode.opening
      ? `left: ${(episode.opening.start / duration) * 100}%; width: ${Math.max(1, ((episode.opening.stop - episode.opening.start) / duration) * 100)}%;`
      : "",
  );

  $effect(() => {
    if (isAndroidPlatform || loadingStream) return;
    syncDiscordWatching({
      anime: details.summary,
      titleLang: settings.titleLanguage,
      lang: settings.language,
      episodeNum: episode.number,
      voiceoverName: voiceover.name,
      providerName: source.providerName,
      usingLocal,
      isPip: pip.isPip,
      paused,
      timePos,
      duration,
    });
  });
  const endingStyle = $derived(
    duration > 0 && episode.ending
      ? `left: ${(episode.ending.start / duration) * 100}%; width: ${Math.max(1, ((episode.ending.stop - episode.ending.start) / duration) * 100)}%;`
      : "",
  );

  function updateSeekHover(clientX: number, rect: DOMRect) {
    if (rect.width <= 0 || duration <= 0) return;
    const ratio = Math.min(1, Math.max(0, (clientX - rect.left) / rect.width));
    seekHoverPct = ratio * 100;
    seekHoverSec = ratio * duration;
  }

  function bumpHud() {
    hudVisible = true;
    if (hideTimer) window.clearTimeout(hideTimer);
    hideTimer = window.setTimeout(() => {
      if (!paused && !drawerOpen) hudVisible = false;
    }, 2400);
  }

  async function loadEpisodeStream(ep: EpisodeInfo, vo: VoiceoverOption, src: ProviderSourceMatch, seekTo: number) {
    loadingStream = true;
    errorMsg = null;
    autoSkippedOpening = false;
    nextDismissed = false;
    try {
      const res = await api.getEpisodeStreams({
        providerId: src.providerId,
        episodeRef: ep.episodeRef,
        animeKey: details.summary.animeKey,
        episodeNum: ep.number,
        voiceoverId: vo.id,
      });

      streams = res.streams;
      localPath = res.localFilePath;

      if (res.localFilePath) {
        usingLocal = true;
        activeStream = res.streams[0] ?? null;
        await playerBackend.loadUrl(res.localFilePath, {}, seekTo);
      } else {
        usingLocal = false;
        const chosen =
          res.streams.find((s) => s.quality === preferredQuality) ?? res.streams[0];
        if (!chosen) throw new Error(t.noStreamsPlayer);
        activeStream = chosen;
        preferredQuality = chosen.quality;
        await playerBackend.loadUrl(chosen.url, chosen.headers, seekTo);
      }
    } catch (e) {
      errorMsg = String(e);
    } finally {
      loadingStream = false;
    }
  }

  async function switchStreamQuality(stream: StreamOption) {
    usingLocal = false;
    activeStream = stream;
    preferredQuality = stream.quality;
    await playerBackend.loadUrl(stream.url, stream.headers, timePos);
    await persistProgress();
  }

  async function switchVoiceover(voId: string) {
    const nextVo = source.voiceovers.find((v) => v.id === voId);
    if (!nextVo) return;
    const matchedEp =
      nextVo.episodes.find((e) => Math.abs(e.number - episode.number) < 0.01) ??
      nextVo.episodes[0];
    if (!matchedEp) return;
    voiceover = nextVo;
    episode = matchedEp;
    await loadEpisodeStream(matchedEp, nextVo, source, timePos);
  }

  async function goEpisode(delta: number) {
    const idx = currentEpIndex + delta;
    const nextEp = voiceover.episodes[idx];
    if (!nextEp) return;
    await playSpecificEpisode(nextEp);
  }

  async function playSpecificEpisode(nextEp: EpisodeInfo) {
    episode = nextEp;
    timePos = 0;
    drawerOpen = false;
    await loadEpisodeStream(nextEp, voiceover, source, 0);
  }

  async function persistProgress() {
    await api
      .saveWatchProgress({
        animeKey: details.summary.animeKey,
        lastEpisode: episode.number,
        positionSec: timePos,
        durationSec: duration,
        preferredProviderId: source.providerId,
        preferredVoiceoverId: voiceover.id,
        preferredVoiceoverName: voiceover.name,
        preferredQuality,
        updatedAt: 0,
      })
      .catch(() => {});
  }

  async function togglePlay() {
    await playerBackend.setPaused(!paused);
    bumpHud();
  }

  async function togglePipMode() {
    if (isAndroidPlatform) {
      await api.togglePip(true);
      bumpHud();
      return;
    }
    pip = await api.togglePip();
    bumpHud();
  }

  async function toggleClickThrough() {
    pip = await api.setClickThrough();
  }

  function onKeyDown(e: KeyboardEvent) {
    if (e.code === "Space") {
      e.preventDefault();
      togglePlay();
    } else if (e.code === "ArrowRight") {
      playerBackend.seekRelative(5);
      bumpHud();
    } else if (e.code === "ArrowLeft") {
      playerBackend.seekRelative(-5);
      bumpHud();
    } else if (e.key === "p" || e.key === "P") {
      togglePipMode();
    } else if (e.code === "Escape") {
      if (drawerOpen) {
        drawerOpen = false;
      } else if (pip.isPip) {
        api.togglePip(false);
      } else {
        handleClose();
      }
    }
  }

  async function handleClose() {
    await persistProgress();
    if (pip.isPip && !isAndroidPlatform) {
      await api.togglePip(false);
    }
    await playerBackend.stopAndDestroy();
    onClose();
  }

  function onAndroidBack() {
    if (drawerOpen) {
      drawerOpen = false;
      return;
    }
    handleClose();
  }

  onMount(async () => {
    document.documentElement.classList.add("player-active");
    document.body.classList.add("player-active");
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("hikari-android-back", onAndroidBack);

    playerBackend.setPipListener((val) => {
      androidPip = val;
    });

    try {
      await playerBackend.ensureInit(settings, {
        onPauseChange: (p) => (paused = p),
        onTimePos: (t) => {
          timePos = t;
          if (
            settings.autoSkipOpening &&
            !autoSkippedOpening &&
            episode.opening &&
            t >= episode.opening.start &&
            t < episode.opening.stop - 2
          ) {
            autoSkippedOpening = true;
            playerBackend.seekAbsolute(episode.opening.stop);
          }
        },
        onDuration: (d) => (duration = d),
        onVolume: (v) => (volume = v),
        onEof: () => {
          if (!nextDismissed && currentEpIndex >= 0 && currentEpIndex + 1 < voiceover.episodes.length) {
            goEpisode(1);
          }
        },
        onError: (msg) => {
          errorMsg = msg;
          loadingStream = false;
        },
      });

      unsubs.push(
        await api.onPipStatusChanged((s) => {
          pip = s;
        }),
      );
      unsubs.push(
        await api.onGlobalPlayPause(() => {
          togglePlay();
        }),
      );

      pip = await api.getPipStatus();
      await loadEpisodeStream(episode, voiceover, source, startSec);

      saveTimer = window.setInterval(() => {
        persistProgress();
      }, 6000);
      bumpHud();
    } catch (e) {
      errorMsg = String(e);
      loadingStream = false;
    }
  });

  onDestroy(() => {
    document.documentElement.classList.remove("player-active");
    document.body.classList.remove("player-active");
    window.removeEventListener("keydown", onKeyDown);
    window.removeEventListener("hikari-android-back", onAndroidBack);
    playerBackend.setPipListener(null);
    if (hideTimer) window.clearTimeout(hideTimer);
    if (hintTimer) window.clearTimeout(hintTimer);
    if (tapTimer) window.clearTimeout(tapTimer);
    if (saveTimer) window.clearInterval(saveTimer);
    unsubs.forEach((u) => u());
  });
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="player-stage {pip.isPip ? 'is-pip' : ''}"
  onmousemove={bumpHud}
  ondblclick={(e) => {
    if (!isOverlayUiTarget(e.target)) togglePlay();
  }}
  ontouchstart={handleTouchStart}
  ontouchmove={handleTouchMove}
  ontouchend={handleTouchEnd}
>
  {#if tapFeedback && !androidPip}
    <div class="tap-ripple {tapFeedback.side}">
      <span>{tapFeedback.label}</span>
    </div>
  {/if}

  {#if gestureHint && !androidPip}
    <div class="center-pill">{gestureHint}</div>
  {:else if loadingStream && !androidPip}
    <div class="center-pill">{t.loadingStream}</div>
  {:else if errorMsg && !androidPip}
    <div class="center-pill error">{errorMsg}</div>
  {/if}

  {#if !androidPip && inOpening && episode.opening}
    <button
      class="skip-btn"
      onclick={() => episode.opening && playerBackend.seekAbsolute(episode.opening.stop)}
    >
      {t.skipOpening}
    </button>
  {:else if !androidPip && inEnding && episode.ending && !showNextUp}
    <button
      class="skip-btn"
      onclick={() => episode.ending && playerBackend.seekAbsolute(episode.ending.stop)}
    >
      {t.skipEnding}
    </button>
  {/if}

  {#if showNextUp && nextEpisode}
    <div class="next-card">
      <div class="next-meta">
        <span class="next-kicker">{t.nextUpLabel} · {Math.max(1, Math.ceil(remainingSec))}s</span>
        <span class="next-title">
          {t.episodeWord} {nextEpisode.number}{nextEpisode.title ? ` — ${nextEpisode.title}` : ""}
        </span>
      </div>
      <div class="next-actions">
        <button class="btn primary sm" onclick={() => playSpecificEpisode(nextEpisode)}>
          {t.watchNextNow}
        </button>
        <button class="hud-btn sm" onclick={() => (nextDismissed = true)}>
          {t.dismissBtn}
        </button>
      </div>
    </div>
  {/if}

  {#if !androidPip}
  <div class="hud {hudVisible || paused || drawerOpen ? 'visible' : ''}">
    <div class="top-bar" data-tauri-drag-region={pip.isPip ? "" : undefined}>
      <div class="title-block" data-tauri-drag-region={pip.isPip ? "" : undefined}>
        {#if !pip.isPip}
          <button class="hud-btn" onclick={handleClose}>{t.backBtn}</button>
        {/if}
        <span class="now-playing">
          {playerTitle} · {t.epAbbr} {episode.number}
          {#if usingLocal}<span class="offline-tag">{t.offlineTag}</span>{/if}
        </span>
      </div>

      <div class="top-actions">
        {#if !pip.isPip}
          <button
            class="hud-btn {drawerOpen ? 'active' : ''}"
            onclick={() => {
              drawerOpen = !drawerOpen;
              bumpHud();
            }}
          >
            ☰ {t.episodesDrawerBtn}
          </button>
        {/if}
        {#if pip.isPip}
          <button class="hud-btn sm" onclick={() => api.resizePipAspect(360)}>S</button>
          <button class="hud-btn sm" onclick={() => api.resizePipAspect(480)}>M</button>
          <button class="hud-btn sm" onclick={() => api.resizePipAspect(680)}>L</button>
          <button
            class="hud-btn sm {pip.clickThrough ? 'active' : ''}"
            onclick={toggleClickThrough}
            title={t.gameModeTitle}
          >
            {t.gameMode}
          </button>
        {/if}
        <button class="hud-btn" onclick={togglePipMode} title={t.pipTitle}>
          {pip.isPip ? t.pipExpand : "PiP"}
        </button>
        {#if pip.isPip}
          <button class="hud-btn" onclick={handleClose}>✕</button>
        {/if}
      </div>
    </div>

    <div class="bottom-bar">
      <div
        class="seek-wrap"
        onmousemove={(e) => updateSeekHover(e.clientX, e.currentTarget.getBoundingClientRect())}
        onmouseleave={() => (seekHoverPct = null)}
        ontouchmove={(e) => {
          const touch = e.touches[0];
          if (touch) updateSeekHover(touch.clientX, e.currentTarget.getBoundingClientRect());
        }}
        ontouchend={() => (seekHoverPct = null)}
      >
        <div class="seek-track">
          {#if openingStyle}
            <div class="seek-seg op" style={openingStyle}></div>
          {/if}
          {#if endingStyle}
            <div class="seek-seg ed" style={endingStyle}></div>
          {/if}
          <div class="seek-fill" style="width: {progressPct}%"></div>
        </div>
        {#if seekHoverPct !== null}
          <div class="seek-preview" style="left: {seekHoverPct}%">{formatClock(seekHoverSec)}</div>
        {/if}
        <input
          class="seek"
          type="range"
          min="0"
          max={Math.max(1, duration)}
          step="0.5"
          value={timePos}
          oninput={(e) => playerBackend.seekAbsolute(Number((e.target as HTMLInputElement).value))}
        />
      </div>

      <div class="controls">
        <div class="left">
          <button class="hud-btn" onclick={togglePlay}>{paused ? "▶" : "❚❚"}</button>
          {#if !pip.isPip}
            <button class="hud-btn" onclick={() => goEpisode(-1)} disabled={currentEpIndex <= 0}>
              ⏮
            </button>
            <button
              class="hud-btn"
              onclick={() => goEpisode(1)}
              disabled={currentEpIndex < 0 || currentEpIndex >= voiceover.episodes.length - 1}
            >
              ⏭
            </button>
          {/if}
          <span class="time">{formatClock(timePos)} / {formatClock(duration)}</span>
        </div>

        {#if !pip.isPip}
          <div class="right">
            <select
              class="hud-select"
              value={voiceover.id}
              onchange={(e) => switchVoiceover((e.target as HTMLSelectElement).value)}
            >
              {#each source.voiceovers as vo}
                <option value={vo.id}>{vo.name}</option>
              {/each}
            </select>

            {#if streams.length > 0}
              <select
                class="hud-select"
                value={activeStream?.quality ?? ""}
                onchange={(e) => {
                  const q = (e.target as HTMLSelectElement).value;
                  const st = streams.find((s) => s.quality === q);
                  if (st) switchStreamQuality(st);
                }}
              >
                {#each streams as st}
                  <option value={st.quality}>{st.quality}</option>
                {/each}
              </select>
            {/if}

            <select
              class="hud-select"
              value={String(speed)}
              onchange={(e) => {
                speed = Number((e.target as HTMLSelectElement).value);
                playerBackend.setSpeed(speed);
              }}
            >
              <option value="1">1.0x</option>
              <option value="1.25">1.25x</option>
              <option value="1.5">1.5x</option>
              <option value="2">2.0x</option>
            </select>

            {#if !isAndroidPlatform}
              <input
                class="vol"
                type="range"
                min="0"
                max="130"
                value={volume}
                oninput={(e) => playerBackend.setVolume(Number((e.target as HTMLInputElement).value))}
                title={t.volumeTitle}
              />
            {/if}

            {#if activeStream}
              <button
                class="hud-btn"
                onclick={() => activeStream && onDownloadCurrent(activeStream, episode, voiceover, source)}
                title={t.downloadEpisodeTitle}
              >
                ⬇
              </button>
            {/if}
          </div>
        {/if}
      </div>
    </div>
  </div>
  {/if}

  {#if drawerOpen && !pip.isPip && !androidPip}
    <div class="drawer-backdrop" role="presentation" onclick={() => (drawerOpen = false)}>
      <div
        class="ep-drawer"
        role="dialog"
        aria-modal="true"
        tabindex="-1"
        onclick={(e) => e.stopPropagation()}
        onkeydown={(e) => e.stopPropagation()}
      >
        <div class="drawer-head">
          <span>{t.episodesDrawerBtn} ({voiceover.episodes.length})</span>
          <button class="hud-btn sm" onclick={() => (drawerOpen = false)}>✕</button>
        </div>

        <div class="drawer-section">
          <div class="drawer-label">{t.voiceoverLabel}</div>
          <div class="drawer-chips">
            {#each source.voiceovers as vo (vo.id)}
              <button
                class="pill drawer-pill {vo.id === voiceover.id ? 'active' : ''}"
                onclick={() => switchVoiceover(vo.id)}
              >
                {vo.name}
              </button>
            {/each}
          </div>
        </div>

        {#if streams.length > 1}
          <div class="drawer-section">
            <div class="drawer-label">{t.qualityLabel}</div>
            <div class="drawer-chips">
              {#each streams as st (st.quality)}
                <button
                  class="pill drawer-pill {activeStream?.quality === st.quality ? 'active' : ''}"
                  onclick={() => switchStreamQuality(st)}
                >
                  {st.quality}
                </button>
              {/each}
            </div>
          </div>
        {/if}

        <div class="drawer-eps">
          {#each voiceover.episodes as ep (ep.number + ep.episodeRef)}
            {@const isPlaying = Math.abs(ep.number - episode.number) < 0.01}
            <button
              class="drawer-ep {isPlaying ? 'active' : ''}"
              onclick={() => playSpecificEpisode(ep)}
            >
              <span class="drawer-ep-num">{t.episodeWord} {ep.number}</span>
              {#if ep.title}
                <span class="drawer-ep-title">{ep.title}</span>
              {/if}
            </button>
          {/each}
        </div>
      </div>
    </div>
  {/if}
</div>

<style>
  .player-stage {
    position: fixed;
    inset: 0;
    background: transparent;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    z-index: 60;
  }

  .player-stage.is-pip {
    border: 1px solid rgba(255, 255, 255, 0.22);
    border-radius: 8px;
  }

  .hud {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    opacity: 0;
    transition: opacity 0.2s;
    pointer-events: none;
  }

  .hud.visible {
    opacity: 1;
    pointer-events: auto;
  }

  .top-bar {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 12px 16px;
    background: linear-gradient(to bottom, rgba(8, 10, 16, 0.85), transparent);
    gap: 8px;
  }

  .title-block,
  .top-actions {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .now-playing {
    font-size: 13.5px;
    font-weight: 600;
    text-shadow: 0 1px 4px rgba(0, 0, 0, 0.9);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 48vw;
  }

  .offline-tag {
    margin-left: 6px;
    padding: 2px 6px;
    border-radius: 4px;
    background: var(--success);
    color: #06210f;
    font-size: 10px;
    font-weight: 700;
  }

  .bottom-bar {
    padding: 10px 16px 14px;
    background: linear-gradient(to top, rgba(8, 10, 16, 0.9), transparent);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .seek-wrap {
    position: relative;
    height: 22px;
    display: flex;
    align-items: center;
  }

  .seek-track {
    position: relative;
    width: 100%;
    height: 5px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.22);
    overflow: hidden;
    transition: height 0.14s ease;
    pointer-events: none;
  }

  .seek-wrap:hover .seek-track,
  .seek-wrap:active .seek-track {
    height: 8px;
  }

  .seek-seg {
    position: absolute;
    top: 0;
    bottom: 0;
    z-index: 1;
    border-radius: 999px;
  }

  .seek-seg.op {
    background: rgba(251, 191, 36, 0.72);
  }

  .seek-seg.ed {
    background: rgba(56, 189, 248, 0.72);
  }

  .seek-fill {
    position: relative;
    z-index: 2;
    height: 100%;
    background: var(--accent);
    border-radius: 999px;
  }

  .seek-preview {
    position: absolute;
    bottom: 26px;
    transform: translateX(-50%);
    padding: 3px 7px;
    border-radius: 6px;
    background: rgba(12, 14, 22, 0.92);
    border: 1px solid rgba(255, 255, 255, 0.16);
    font-size: 11px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    pointer-events: none;
    white-space: nowrap;
  }

  .seek {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    margin: 0;
    opacity: 0;
    cursor: pointer;
    z-index: 3;
  }

  .controls {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 10px;
  }

  .left,
  .right {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .hud-btn {
    padding: 6px 10px;
    border-radius: 7px;
    background: rgba(20, 24, 36, 0.78);
    border: 1px solid rgba(255, 255, 255, 0.14);
    font-size: 12.5px;
  }

  @media (hover: hover) {
    .hud-btn:hover {
      background: rgba(var(--accent-rgb), 0.85);
    }
  }

  .hud-btn.sm {
    padding: 4px 7px;
    font-size: 11px;
  }

  .hud-btn.active {
    background: var(--accent);
    border-color: transparent;
  }

  .hud-select {
    background: rgba(20, 24, 36, 0.85);
    border: 1px solid rgba(255, 255, 255, 0.14);
    border-radius: 7px;
    padding: 5px 8px;
    font-size: 12px;
  }

  .time {
    font-size: 12px;
    color: #e2e6f3;
    font-variant-numeric: tabular-nums;
  }

  .vol {
    width: 78px;
    accent-color: var(--accent);
  }

  .tap-ripple {
    position: absolute;
    top: 50%;
    transform: translateY(-50%);
    width: 112px;
    height: 112px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: rgba(12, 14, 22, 0.78);
    border: 1px solid rgba(var(--accent-rgb), 0.55);
    color: #fff;
    font-size: 15px;
    font-weight: 700;
    pointer-events: none;
    z-index: 4;
    animation: tapPulse 0.45s ease;
  }

  .tap-ripple.left {
    left: 11%;
  }

  .tap-ripple.right {
    right: 11%;
  }

  @keyframes tapPulse {
    from {
      opacity: 0;
      transform: translateY(-50%) scale(0.84);
    }
    to {
      opacity: 1;
      transform: translateY(-50%) scale(1);
    }
  }

  .center-pill {
    position: absolute;
    top: 50%;
    left: 50%;
    transform: translate(-50%, -50%);
    padding: 10px 16px;
    border-radius: 10px;
    background: rgba(12, 14, 22, 0.85);
    border: 1px solid var(--border);
    font-size: 13px;
    z-index: 2;
  }

  .center-pill.error {
    border-color: var(--accent);
    color: #fda4af;
  }

  .skip-btn {
    position: absolute;
    right: 20px;
    bottom: 84px;
    padding: 8px 14px;
    border-radius: 8px;
    background: rgba(var(--accent-rgb), 0.92);
    color: #fff;
    font-size: 13px;
    font-weight: 600;
    z-index: 5;
    pointer-events: auto;
  }

  .next-card {
    position: absolute;
    right: 20px;
    bottom: 88px;
    z-index: 6;
    width: min(320px, calc(100vw - 32px));
    padding: 12px 14px;
    border-radius: 12px;
    background: rgba(16, 19, 30, 0.94);
    border: 1px solid rgba(var(--accent-rgb), 0.5);
    box-shadow: 0 12px 28px rgba(0, 0, 0, 0.55);
    display: flex;
    flex-direction: column;
    gap: 10px;
    pointer-events: auto;
  }

  .next-meta {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .next-kicker {
    font-size: 11px;
    font-weight: 700;
    color: var(--accent-hover);
  }

  .next-title {
    font-size: 13px;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .next-actions {
    display: flex;
    gap: 8px;
    align-items: center;
  }

  .drawer-backdrop {
    position: absolute;
    inset: 0;
    z-index: 9;
    background: rgba(5, 7, 12, 0.45);
    display: flex;
    justify-content: flex-end;
    pointer-events: auto;
  }

  .ep-drawer {
    width: min(340px, 86vw);
    height: 100%;
    background: rgba(14, 17, 28, 0.95);
    border-left: 1px solid rgba(255, 255, 255, 0.12);
    padding: 14px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    overflow: hidden;
  }

  .drawer-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 14px;
    font-weight: 700;
    flex-shrink: 0;
  }

  .drawer-section {
    display: flex;
    flex-direction: column;
    gap: 6px;
    flex-shrink: 0;
  }

  .drawer-label {
    font-size: 11.5px;
    color: var(--muted);
  }

  .drawer-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    max-height: 124px;
    overflow-y: auto;
    padding-right: 4px;
    flex-shrink: 0;
  }

  .drawer-pill {
    flex-shrink: 0;
    font-size: 11.5px;
  }

  .drawer-eps {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 6px;
    -webkit-overflow-scrolling: touch;
  }

  .drawer-ep {
    display: flex;
    flex-direction: column;
    flex-shrink: 0;
    gap: 3px;
    text-align: left;
    padding: 10px 12px;
    border-radius: 9px;
    background: rgba(255, 255, 255, 0.04);
    border: 1px solid rgba(255, 255, 255, 0.08);
  }

  .drawer-ep.active {
    background: rgba(var(--accent-rgb), 0.18);
    border-color: var(--accent);
  }

  .drawer-ep-num {
    font-size: 13px;
    font-weight: 600;
    line-height: 1.3;
  }

  .drawer-ep-title {
    font-size: 11.5px;
    line-height: 1.35;
    padding-bottom: 1px;
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  :global(html.is-android) .top-bar {
    padding: calc(10px + env(safe-area-inset-top)) calc(14px + env(safe-area-inset-right)) 10px calc(14px + env(safe-area-inset-left));
  }

  :global(html.is-android) .title-block {
    flex: 1;
    min-width: 0;
  }

  :global(html.is-android) .now-playing {
    max-width: 100%;
    font-size: 13px;
  }

  :global(html.is-android) .bottom-bar {
    padding: 10px calc(14px + env(safe-area-inset-right)) calc(12px + env(safe-area-inset-bottom)) calc(14px + env(safe-area-inset-left));
    gap: 10px;
  }

  :global(html.is-android) .seek-wrap {
    height: 30px;
  }

  :global(html.is-android) .seek-track {
    height: 7px;
  }

  :global(html.is-android) .controls {
    flex-wrap: wrap;
    gap: 8px;
  }

  :global(html.is-android) .left,
  :global(html.is-android) .right {
    flex-wrap: wrap;
    gap: 6px;
  }

  :global(html.is-android) .hud-btn {
    min-height: 36px;
    padding: 6px 12px;
    font-size: 13px;
  }

  :global(html.is-android) .hud-select {
    min-height: 36px;
    max-width: 145px;
    font-size: 12px;
  }

  :global(html.is-android) .skip-btn,
  :global(html.is-android) .next-card {
    right: calc(16px + env(safe-area-inset-right));
    bottom: calc(106px + env(safe-area-inset-bottom));
  }

  :global(html.is-android) .skip-btn {
    padding: 10px 16px;
    font-size: 13.5px;
  }

  :global(html.is-android) .ep-drawer {
    padding: calc(12px + env(safe-area-inset-top)) calc(14px + env(safe-area-inset-right)) calc(14px + env(safe-area-inset-bottom)) 14px;
  }

  :global(html.is-android) .drawer-chips {
    flex-wrap: nowrap;
    max-height: none;
    overflow-x: auto;
    overflow-y: visible;
    padding-right: 0;
    padding-bottom: 2px;
    scrollbar-width: none;
    -webkit-overflow-scrolling: touch;
  }

  :global(html.is-android) .drawer-chips::-webkit-scrollbar {
    display: none;
  }

  :global(html.is-android) .drawer-ep {
    min-height: 48px;
    padding: 10px 12px;
    justify-content: center;
  }
</style>
