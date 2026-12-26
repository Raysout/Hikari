import { getAndroidDeviceInfo, isAndroidPlatform } from "./player";

export type TvDirection = "up" | "down" | "left" | "right";
export type TvNavAction = TvDirection | "select" | "back";

type TvModeListener = (isTv: boolean) => void;
type TvKeyInterceptor = (action: TvNavAction, event: KeyboardEvent) => boolean;

const TV_MODE_STORAGE_KEY = "hikari.tvMode";
const TV_UA_REGEX = /Android TV|GoogleTV|BRAVIA|AFT[A-Z0-9]|MIBOX|SHIELD|SmartTV|CrKey|\bTV\b/i;

const FOCUSABLE_SELECTOR = [
  'button:not([disabled])',
  'a[href]',
  'input:not([disabled]):not([type="hidden"])',
  'select:not([disabled])',
  'textarea:not([disabled])',
  '[tabindex]:not([tabindex="-1"])',
  '[data-tv-focusable]:not([disabled])',
].join(",");

const SCOPE_PRIORITY: Record<string, number> = {
  popover: 50,
  drawer: 40,
  player: 30,
  modal: 20,
  main: 10,
};

let tvModeActive = false;
let initialized = false;
let currentFocusedEl: HTMLElement | null = null;
let editingInputEl: HTMLInputElement | HTMLTextAreaElement | null = null;
let keyInterceptor: TvKeyInterceptor | null = null;
let backHandler: (() => void) | null = null;

const tvListeners = new Set<TvModeListener>();
const focusBookmarks = new Map<string, HTMLElement>();

function checkUrlOrStorageTvFlag(): boolean | null {
  if (typeof window === "undefined") return null;
  try {
    const params = new URLSearchParams(window.location.search);
    const param = params.get("tv");
    if (param === "1" || param === "true") return true;
    if (param === "0" || param === "false") return false;
  } catch {
    // ignore
  }
  try {
    const stored = localStorage.getItem(TV_MODE_STORAGE_KEY);
    if (stored === "1" || stored === "true") return true;
    if (stored === "0" || stored === "false") return false;
  } catch {
    // ignore
  }
  return null;
}

function applyTvClass(enabled: boolean) {
  tvModeActive = enabled;
  if (typeof document !== "undefined") {
    document.documentElement.classList.toggle("is-tv", enabled);
  }
  for (const cb of tvListeners) {
    try {
      cb(enabled);
    } catch {
      // ignore subscriber errors
    }
  }
}

// Synchronous initial guess before async plugin query resolves
(() => {
  const override = checkUrlOrStorageTvFlag();
  if (override !== null) {
    applyTvClass(override);
  } else if (typeof navigator !== "undefined" && TV_UA_REGEX.test(navigator.userAgent)) {
    applyTvClass(true);
  }
})();

export function isTvMode(): boolean {
  return tvModeActive;
}

export function subscribeTvMode(cb: TvModeListener): () => void {
  tvListeners.add(cb);
  cb(tvModeActive);
  return () => tvListeners.delete(cb);
}

export function setTvModeOverride(enabled: boolean | null) {
  try {
    if (enabled === null) {
      localStorage.removeItem(TV_MODE_STORAGE_KEY);
    } else {
      localStorage.setItem(TV_MODE_STORAGE_KEY, enabled ? "1" : "0");
    }
  } catch {
    // ignore
  }
  if (enabled !== null) {
    applyTvClass(enabled);
  }
}

export async function initTvMode(): Promise<boolean> {
  if (initialized) return tvModeActive;
  initialized = true;

  const override = checkUrlOrStorageTvFlag();
  if (override !== null) {
    applyTvClass(override);
    return tvModeActive;
  }

  if (isAndroidPlatform) {
    const info = await getAndroidDeviceInfo();
    if (info && typeof info.isTv === "boolean") {
      applyTvClass(info.isTv);
      return tvModeActive;
    }
  }

  return tvModeActive;
}

export function setTvKeyInterceptor(fn: TvKeyInterceptor | null) {
  keyInterceptor = fn;
}

export function setTvBackHandler(fn: (() => void) | null) {
  backHandler = fn;
}

export function saveFocusBookmark(key: string) {
  const el = currentFocusedEl || (document.activeElement as HTMLElement | null);
  if (el && el !== document.body && el !== document.documentElement) {
    focusBookmarks.set(key, el);
  }
}

export function restoreFocusBookmark(key: string): boolean {
  const el = focusBookmarks.get(key);
  focusBookmarks.delete(key);
  if (el && el.isConnected && isElementFocusable(el)) {
    focusElement(el);
    return true;
  }
  return false;
}

function isTextInput(el: Element | null): el is HTMLInputElement | HTMLTextAreaElement {
  if (!el) return false;
  if (el.tagName === "TEXTAREA") return true;
  if (el.tagName !== "INPUT") return false;
  const type = ((el as HTMLInputElement).type || "text").toLowerCase();
  return !["range", "checkbox", "radio", "button", "submit", "reset", "color", "file", "hidden"].includes(type);
}

function isRangeInput(el: Element | null): el is HTMLInputElement {
  return Boolean(el && el.tagName === "INPUT" && (el as HTMLInputElement).type === "range");
}

function isElementVisible(el: HTMLElement): boolean {
  if (!el.isConnected) return false;
  if (el.closest("[data-tv-ignore]")) return false;
  const rect = el.getBoundingClientRect();
  if (rect.width < 2 || rect.height < 2) return false;
  const style = window.getComputedStyle(el);
  if (style.display === "none" || style.visibility === "hidden" || style.pointerEvents === "none") {
    return false;
  }
  // Allow transparent range inputs marked explicitly as focusable (e.g. player seek bar)
  if (Number(style.opacity) === 0 && !el.hasAttribute("data-tv-focusable") && !isRangeInput(el)) {
    return false;
  }
  return true;
}

function isElementFocusable(el: HTMLElement): boolean {
  if (!isElementVisible(el)) return false;
  if ((el as HTMLButtonElement).disabled) return false;
  if (el.getAttribute("aria-disabled") === "true") return false;
  return true;
}

function getActiveScopeRoot(): HTMLElement {
  const scopes = Array.from(document.querySelectorAll<HTMLElement>("[data-tv-scope]")).filter(
    (s) => isElementVisible(s),
  );
  if (scopes.length === 0) return document.body;

  let best = scopes[0];
  let bestPrio = SCOPE_PRIORITY[best.dataset.tvScope || ""] ?? 15;
  for (let i = 1; i < scopes.length; i++) {
    const s = scopes[i];
    const prio = SCOPE_PRIORITY[s.dataset.tvScope || ""] ?? 15;
    if (prio >= bestPrio) {
      best = s;
      bestPrio = prio;
    }
  }
  return best;
}

function getFocusableIn(root: HTMLElement): HTMLElement[] {
  const list = Array.from(root.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR));
  return list.filter((el) => isElementFocusable(el));
}

function clearFocusedHighlight() {
  if (currentFocusedEl) {
    currentFocusedEl.classList.remove("tv-focused");
    if (isTextInput(currentFocusedEl) && currentFocusedEl !== editingInputEl) {
      // keep readonly on TV unless editing
    }
  }
}

function exitTextEditing() {
  if (!editingInputEl) return;
  const inp = editingInputEl;
  editingInputEl = null;
  inp.classList.remove("tv-editing");
  if (tvModeActive) {
    inp.readOnly = true;
  }
}

export function focusElement(el: HTMLElement | null, scroll = true) {
  if (!el || !el.isConnected) return;
  if (editingInputEl && editingInputEl !== el) {
    exitTextEditing();
  }
  clearFocusedHighlight();
  currentFocusedEl = el;
  el.classList.add("tv-focused");

  // On Google TV, keep text inputs readOnly on D-pad highlight so the on-screen
  // keyboard doesn't jump open until user explicitly presses OK/Enter.
  if (tvModeActive && isTextInput(el) && editingInputEl !== el) {
    el.readOnly = true;
  }

  try {
    el.focus({ preventScroll: true });
  } catch {
    try {
      el.focus();
    } catch {
      // ignore
    }
  }

  if (scroll) {
    try {
      el.scrollIntoView({ block: "nearest", inline: "nearest", behavior: "smooth" });
    } catch {
      el.scrollIntoView(false);
    }
  }

  el.dispatchEvent(new CustomEvent("tv-focus", { bubbles: true }));
}

export function focusFirstInScope(
  target?: string | HTMLElement | null,
  preferredSelector = "[data-tv-autofocus]",
): boolean {
  if (!tvModeActive) return false;
  let root: HTMLElement | null = null;
  if (typeof target === "string") {
    root = document.querySelector<HTMLElement>(target);
  } else if (target instanceof HTMLElement) {
    root = target;
  } else {
    root = getActiveScopeRoot();
  }
  if (!root) root = getActiveScopeRoot();

  const preferred = root.querySelector<HTMLElement>(preferredSelector);
  if (preferred && isElementFocusable(preferred)) {
    focusElement(preferred);
    return true;
  }

  const candidates = getFocusableIn(root);
  if (candidates.length > 0) {
    focusElement(candidates[0]);
    return true;
  }
  return false;
}

function findNextElement(current: HTMLElement, dir: TvDirection, candidates: HTMLElement[]): HTMLElement | null {
  // Check explicit override attribute like data-tv-next-down=".play-btn"
  const overrideAttr = `data-tv-next-${dir}`;
  const overrideSelector = current.getAttribute(overrideAttr);
  if (overrideSelector) {
    const scope = getActiveScopeRoot();
    const explicit =
      scope.querySelector<HTMLElement>(overrideSelector) ||
      document.querySelector<HTMLElement>(overrideSelector);
    if (explicit && isElementFocusable(explicit)) {
      return explicit;
    }
  }

  const cr = current.getBoundingClientRect();
  const cx = cr.left + cr.width / 2;
  const cy = cr.top + cr.height / 2;

  let bestEl: HTMLElement | null = null;
  let bestScore = Number.POSITIVE_INFINITY;

  for (const el of candidates) {
    if (el === current) continue;
    const r = el.getBoundingClientRect();
    const ex = r.left + r.width / 2;
    const ey = r.top + r.height / 2;

    let primary = 0;
    let secondary = 0;
    let overlaps = false;

    if (dir === "up") {
      if (ey >= cy - 2) continue;
      if (r.bottom > cr.bottom + 4) continue;
      primary = Math.max(0, cr.top - r.bottom) + (cy - ey) * 0.25;
      secondary = Math.abs(ex - cx);
      overlaps = r.right > cr.left + 4 && r.left < cr.right - 4;
    } else if (dir === "down") {
      if (ey <= cy + 2) continue;
      if (r.top < cr.top - 4) continue;
      primary = Math.max(0, r.top - cr.bottom) + (ey - cy) * 0.25;
      secondary = Math.abs(ex - cx);
      overlaps = r.right > cr.left + 4 && r.left < cr.right - 4;
    } else if (dir === "left") {
      if (ex >= cx - 2) continue;
      if (r.right > cr.right + 4) continue;
      primary = Math.max(0, cr.left - r.right) + (cx - ex) * 0.25;
      secondary = Math.abs(ey - cy);
      overlaps = r.bottom > cr.top + 4 && r.top < cr.bottom - 4;
    } else {
      if (ex <= cx + 2) continue;
      if (r.left < cr.left - 4) continue;
      primary = Math.max(0, r.left - cr.right) + (ex - cx) * 0.25;
      secondary = Math.abs(ey - cy);
      overlaps = r.bottom > cr.top + 4 && r.top < cr.bottom - 4;
    }

    const score = overlaps
      ? primary + secondary * 0.55
      : primary * 1.45 + secondary * 2.8 + 40;

    if (score < bestScore) {
      bestScore = score;
      bestEl = el;
    }
  }

  return bestEl;
}

function mapKeyToAction(e: KeyboardEvent): TvNavAction | null {
  const key = e.key;
  const code = e.keyCode || e.which;

  if (key === "ArrowUp" || code === 19) return "up";
  if (key === "ArrowDown" || code === 20) return "down";
  if (key === "ArrowLeft" || code === 21) return "left";
  if (key === "ArrowRight" || code === 22) return "right";
  if (key === "Enter" || code === 23 || code === 66) return "select";
  if (key === "Escape" || key === "BrowserBack" || key === "GoBack" || code === 4) return "back";
  if (key === "Backspace" && !editingInputEl) return "back";
  return null;
}

function adjustRangeInput(el: HTMLInputElement, deltaSign: -1 | 1) {
  const min = Number(el.min || "0");
  const max = Number(el.max || "100");
  const customStep = Number(el.dataset.tvStep || "0");
  const baseStep = Number(el.step || "1");
  const step = customStep > 0 ? customStep : Math.max(baseStep, (max - min) / 20);
  const current = Number(el.value || "0");
  const next = Math.max(min, Math.min(max, current + deltaSign * step));
  el.value = String(next);
  el.dispatchEvent(new Event("input", { bubbles: true }));
  el.dispatchEvent(new Event("change", { bubbles: true }));
}

export function startTvNavigation(): () => void {
  const onKeyDown = (e: KeyboardEvent) => {
    if (!tvModeActive) return;

    const action = mapKeyToAction(e);
    if (!action) return;

    // While actively typing in a text input, allow normal typing & cursor movement;
    // Escape exits edit mode, Enter submits form and exits edit mode.
    if (editingInputEl) {
      if (action === "back") {
        e.preventDefault();
        e.stopPropagation();
        exitTextEditing();
        return;
      }
      if (action === "select") {
        // Let form submit run, then drop back out of edit mode cleanly
        window.setTimeout(() => {
          exitTextEditing();
        }, 40);
        return;
      }
      if (action === "up" || action === "down") {
        exitTextEditing();
        // fall through to navigate away
      } else {
        return;
      }
    }

    // Allow active screen (e.g., PlayerOverlay) to intercept remote keys first
    if (keyInterceptor && keyInterceptor(action, e)) {
      return;
    }

    if (action === "back") {
      e.preventDefault();
      e.stopPropagation();
      backHandler?.();
      return;
    }

    const scope = getActiveScopeRoot();
    const candidates = getFocusableIn(scope);
    if (candidates.length === 0) return;

    let active = currentFocusedEl;
    if (!active || !active.isConnected || !scope.contains(active) || !isElementFocusable(active)) {
      const domActive = document.activeElement as HTMLElement | null;
      if (domActive && scope.contains(domActive) && isElementFocusable(domActive)) {
        active = domActive;
      } else {
        active = null;
      }
    }

    if (!active) {
      e.preventDefault();
      focusFirstInScope(scope);
      return;
    }

    if (action === "select") {
      e.preventDefault();
      e.stopPropagation();
      if (isTextInput(active)) {
        active.readOnly = false;
        editingInputEl = active;
        active.classList.add("tv-editing");
        active.focus();
        return;
      }
      active.click();
      return;
    }

    // Range inputs use Left/Right to change value, Up/Down to leave
    if (isRangeInput(active) && (action === "left" || action === "right")) {
      e.preventDefault();
      e.stopPropagation();
      adjustRangeInput(active, action === "left" ? -1 : 1);
      return;
    }

    e.preventDefault();
    e.stopPropagation();
    const next = findNextElement(active, action, candidates);
    if (next) {
      focusElement(next);
    }
  };

  const onFocusIn = (e: FocusEvent) => {
    if (!tvModeActive) return;
    const target = e.target as HTMLElement | null;
    if (target && target !== document.body && target !== document.documentElement) {
      if (currentFocusedEl && currentFocusedEl !== target) {
        currentFocusedEl.classList.remove("tv-focused");
      }
      currentFocusedEl = target;
      target.classList.add("tv-focused");
    }
  };

  window.addEventListener("keydown", onKeyDown, true);
  document.addEventListener("focusin", onFocusIn, true);

  return () => {
    window.removeEventListener("keydown", onKeyDown, true);
    document.removeEventListener("focusin", onFocusIn, true);
    exitTextEditing();
    clearFocusedHighlight();
  };
}
