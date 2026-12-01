import {
  command,
  destroy,
  init,
  observeProperties,
  setProperty,
  setVideoMarginRatio,
  type MpvConfig,
  type MpvObservableProperty,
} from "tauri-plugin-libmpv-api";
import type { UnlistenFn } from "@tauri-apps/api/event";
import type { AppSettings } from "./types";

const OBSERVED_PROPERTIES = [
  ["pause", "flag"],
  ["time-pos", "double", "none"],
  ["duration", "double", "none"],
  ["eof-reached", "flag"],
  ["volume", "int64"],
] as const satisfies MpvObservableProperty[];

export interface MpvStateCallbacks {
  onPauseChange?: (paused: boolean) => void;
  onTimePos?: (sec: number) => void;
  onDuration?: (sec: number) => void;
  onEof?: () => void;
  onVolume?: (vol: number) => void;
  onError?: (message: string) => void;
}

class MpvPlayerController {
  private initialized = false;
  private unlisten: UnlistenFn | null = null;

  async ensureInit(settings: AppSettings, cbs: MpvStateCallbacks): Promise<void> {
    if (this.initialized) return;

    const maxBytes = Math.max(16, settings.mpvCacheMb || 64) * 1024 * 1024;
    const mpvConfig: MpvConfig = {
      initialOptions: {
        vo: "gpu",
        hwdec: settings.hwdec || "auto-safe",
        "keep-open": "yes",
        "force-window": "yes",
        cache: "yes",
        "demuxer-max-bytes": String(maxBytes),
        "demuxer-max-back-bytes": String(Math.floor(maxBytes / 4)),
        ytdl: "no",
        "sub-auto": "fuzzy",
      },
      observedProperties: OBSERVED_PROPERTIES,
    };

    await init(mpvConfig);
    this.unlisten = await observeProperties(OBSERVED_PROPERTIES, ({ name, data }) => {
      switch (name) {
        case "pause":
          cbs.onPauseChange?.(Boolean(data));
          break;
        case "time-pos":
          if (typeof data === "number") cbs.onTimePos?.(data);
          break;
        case "duration":
          if (typeof data === "number") cbs.onDuration?.(data);
          break;
        case "eof-reached":
          if (data === true) cbs.onEof?.();
          break;
        case "volume":
          if (typeof data === "number") cbs.onVolume?.(data);
          break;
      }
    });
    this.initialized = true;
  }

  async loadUrl(
    url: string,
    headers: Record<string, string> = {},
    startSec = 0,
  ): Promise<void> {
    const headerFields = Object.entries(headers)
      .map(([k, v]) => `${k}: ${v}`)
      .join(",");
    if (headerFields) {
      await setProperty("http-header-fields", headerFields);
    } else {
      await setProperty("http-header-fields", "");
    }
    await setProperty("start", startSec > 2 ? String(Math.floor(startSec)) : "0");
    await command("loadfile", [url, "replace"]);
    await setProperty("pause", false);
  }

  async setPaused(paused: boolean): Promise<void> {
    if (!this.initialized) return;
    await setProperty("pause", paused);
  }

  async seekAbsolute(sec: number): Promise<void> {
    if (!this.initialized) return;
    await command("seek", [Math.max(0, sec), "absolute"]);
  }

  async seekRelative(delta: number): Promise<void> {
    if (!this.initialized) return;
    await command("seek", [delta, "relative"]);
  }

  async setVolume(vol: number): Promise<void> {
    if (!this.initialized) return;
    await setProperty("volume", Math.max(0, Math.min(130, Math.round(vol))));
  }

  async setSpeed(speed: number): Promise<void> {
    if (!this.initialized) return;
    await setProperty("speed", speed);
  }

  async setMarginRatio(ratio: { top?: number; bottom?: number }): Promise<void> {
    if (!this.initialized) return;
    await setVideoMarginRatio(ratio);
  }

  async stopAndDestroy(): Promise<void> {
    if (!this.initialized) return;
    try {
      await command("stop");
    } catch {
      // ignore stop errors when already idle
    }
    if (this.unlisten) {
      this.unlisten();
      this.unlisten = null;
    }
    await destroy();
    this.initialized = false;
  }
}

export const mpvPlayer = new MpvPlayerController();
