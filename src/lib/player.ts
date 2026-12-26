import { addPluginListener, invoke, type PluginListener } from "@tauri-apps/api/core";
import { mpvPlayer, type MpvStateCallbacks } from "./mpv";
import type { AppSettings } from "./types";

export const isAndroidPlatform =
  typeof navigator !== "undefined" && /Android/i.test(navigator.userAgent);

if (isAndroidPlatform && typeof document !== "undefined") {
  document.documentElement.classList.add("is-android");
}

interface AndroidStateEvent {
  paused?: boolean;
  timePos?: number;
  duration?: number;
  eof?: boolean;
  error?: string;
}

interface AndroidPipEvent {
  isPip: boolean;
}

export type RemoteMediaKeyAction =
  | "play_pause"
  | "play"
  | "pause"
  | "ff"
  | "rw"
  | "next"
  | "prev"
  | "stop"
  | "menu";

interface AndroidMediaKeyEvent {
  action: RemoteMediaKeyAction;
}

export interface AndroidDeviceInfo {
  isTv: boolean;
  sdkInt: number;
}

export async function getAndroidDeviceInfo(): Promise<AndroidDeviceInfo | null> {
  if (!isAndroidPlatform) return null;
  try {
    return await invoke<AndroidDeviceInfo>("plugin:hikari-player|get_device_info");
  } catch {
    return null;
  }
}

export interface VoiceSearchResult {
  text: string;
  cancelled: boolean;
}

export async function startVoiceSearch(
  lang: string,
  prompt = "",
): Promise<VoiceSearchResult> {
  if (isAndroidPlatform) {
    return await invoke<VoiceSearchResult>("plugin:hikari-player|start_voice_search", {
      args: { lang, prompt },
    });
  }

  // Fallback for Desktop / Browser (Web Speech API)
  const w = window as unknown as {
    SpeechRecognition?: new () => {
      lang: string;
      interimResults: boolean;
      maxAlternatives: number;
      onresult: ((ev: { results: ArrayLike<ArrayLike<{ transcript: string }>> }) => void) | null;
      onerror: ((ev: { error: string }) => void) | null;
      onend: (() => void) | null;
      start: () => void;
    };
    webkitSpeechRecognition?: new () => {
      lang: string;
      interimResults: boolean;
      maxAlternatives: number;
      onresult: ((ev: { results: ArrayLike<ArrayLike<{ transcript: string }>> }) => void) | null;
      onerror: ((ev: { error: string }) => void) | null;
      onend: (() => void) | null;
      start: () => void;
    };
  };
  const Ctor = w.SpeechRecognition || w.webkitSpeechRecognition;
  if (!Ctor) {
    throw new Error("Voice recognition is not supported on this device");
  }

  return await new Promise<VoiceSearchResult>((resolve, reject) => {
    const rec = new Ctor();
    rec.lang = lang === "en" ? "en-US" : "ru-RU";
    rec.interimResults = false;
    rec.maxAlternatives = 1;
    let settled = false;
    rec.onresult = (ev) => {
      settled = true;
      const text = ev.results?.[0]?.[0]?.transcript?.trim() ?? "";
      resolve({ text, cancelled: text.length === 0 });
    };
    rec.onerror = (ev) => {
      if (settled) return;
      settled = true;
      if (ev.error === "aborted" || ev.error === "no-speech") {
        resolve({ text: "", cancelled: true });
      } else {
        reject(new Error(ev.error || "Voice recognition failed"));
      }
    };
    rec.onend = () => {
      if (!settled) {
        settled = true;
        resolve({ text: "", cancelled: true });
      }
    };
    rec.start();
  });
}

export async function listenVoiceSearchShortcut(
  cb: () => void,
): Promise<(() => void) | null> {
  if (!isAndroidPlatform) return null;
  try {
    const listener = await addPluginListener("hikari-player", "voiceSearchShortcut", () => {
      cb();
    });
    return () => {
      void listener.unregister().catch(() => {});
    };
  } catch {
    return null;
  }
}

class UnifiedPlayerController {
  private androidInitialized = false;
  private stateListener: PluginListener | null = null;
  private pipListener: PluginListener | null = null;
  private mediaKeyListener: PluginListener | null = null;
  private onAndroidPipChange: ((isPip: boolean) => void) | null = null;
  private onRemoteMediaKey: ((action: RemoteMediaKeyAction) => void) | null = null;

  setPipListener(cb: ((isPip: boolean) => void) | null) {
    this.onAndroidPipChange = cb;
  }

  setMediaKeyListener(cb: ((action: RemoteMediaKeyAction) => void) | null) {
    this.onRemoteMediaKey = cb;
  }

  async ensureInit(settings: AppSettings, cbs: MpvStateCallbacks): Promise<void> {
    if (!isAndroidPlatform) {
      return mpvPlayer.ensureInit(settings, cbs);
    }
    if (this.androidInitialized) return;

    await invoke("plugin:hikari-player|init_player", {
      args: { cacheMb: settings.mpvCacheMb || 64 },
    });

    this.stateListener = await addPluginListener<AndroidStateEvent>(
      "hikari-player",
      "state",
      (ev) => {
        if (typeof ev.paused === "boolean") cbs.onPauseChange?.(ev.paused);
        if (typeof ev.timePos === "number") cbs.onTimePos?.(ev.timePos);
        if (typeof ev.duration === "number") cbs.onDuration?.(ev.duration);
        if (ev.eof === true) cbs.onEof?.();
        if (typeof ev.error === "string" && ev.error.length > 0) cbs.onError?.(ev.error);
      },
    );

    this.pipListener = await addPluginListener<AndroidPipEvent>(
      "hikari-player",
      "pip",
      (ev) => {
        this.onAndroidPipChange?.(Boolean(ev.isPip));
      },
    );

    this.mediaKeyListener = await addPluginListener<AndroidMediaKeyEvent>(
      "hikari-player",
      "mediaKey",
      (ev) => {
        if (ev?.action) this.onRemoteMediaKey?.(ev.action);
      },
    );

    await invoke("plugin:hikari-player|set_landscape", {
      args: { enabled: true },
    }).catch(() => {});

    this.androidInitialized = true;
  }

  async loadUrl(
    url: string,
    headers: Record<string, string> = {},
    startSec = 0,
  ): Promise<void> {
    if (!isAndroidPlatform) {
      return mpvPlayer.loadUrl(url, headers, startSec);
    }
    await invoke("plugin:hikari-player|load", {
      args: { url, headers, startSec },
    });
  }

  async setPaused(paused: boolean): Promise<void> {
    if (!isAndroidPlatform) {
      return mpvPlayer.setPaused(paused);
    }
    if (!this.androidInitialized) return;
    await invoke("plugin:hikari-player|set_paused", { args: { paused } });
  }

  async seekAbsolute(sec: number): Promise<void> {
    if (!isAndroidPlatform) {
      return mpvPlayer.seekAbsolute(sec);
    }
    if (!this.androidInitialized) return;
    await invoke("plugin:hikari-player|seek", {
      args: { positionSec: Math.max(0, sec), relative: false },
    });
  }

  async seekRelative(delta: number): Promise<void> {
    if (!isAndroidPlatform) {
      return mpvPlayer.seekRelative(delta);
    }
    if (!this.androidInitialized) return;
    await invoke("plugin:hikari-player|seek", {
      args: { positionSec: delta, relative: true },
    });
  }

  async setVolume(vol: number): Promise<void> {
    if (!isAndroidPlatform) {
      return mpvPlayer.setVolume(vol);
    }
    if (!this.androidInitialized) return;
    await invoke("plugin:hikari-player|set_volume", {
      args: { volume: Math.max(0, Math.min(100, Math.round(vol))) },
    });
  }

  async setSpeed(speed: number): Promise<void> {
    if (!isAndroidPlatform) {
      return mpvPlayer.setSpeed(speed);
    }
    if (!this.androidInitialized) return;
    await invoke("plugin:hikari-player|set_speed", { args: { speed } });
  }

  async setLandscape(enabled: boolean): Promise<void> {
    if (!isAndroidPlatform) return;
    await invoke("plugin:hikari-player|set_landscape", { args: { enabled } }).catch(
      () => {},
    );
  }

  async setBrightness(value: number): Promise<void> {
    if (!isAndroidPlatform) return;
    await invoke("plugin:hikari-player|set_brightness", { args: { value } }).catch(
      () => {},
    );
  }

  async stopAndDestroy(): Promise<void> {
    if (!isAndroidPlatform) {
      return mpvPlayer.stopAndDestroy();
    }
    if (!this.androidInitialized) return;
    await this.stateListener?.unregister().catch(() => {});
    await this.pipListener?.unregister().catch(() => {});
    await this.mediaKeyListener?.unregister().catch(() => {});
    this.stateListener = null;
    this.pipListener = null;
    this.mediaKeyListener = null;
    await invoke("plugin:hikari-player|destroy_player").catch(() => {});
    this.androidInitialized = false;
  }
}

export const playerBackend = new UnifiedPlayerController();
