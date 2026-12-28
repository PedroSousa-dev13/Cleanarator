// M0.3 — Estado das definições persistentes (JSON em %APPDATA%\Cleanarator).
// A store não importa outros stores (evita ciclos de dependência): quem lê as
// definições no arranque aplica-as a workspace / histórico / developer.

import { create } from "zustand";
import { isDemo, loadSettings, saveSettings } from "../api";
import type { Settings, SettingsWarning } from "../api";
import { filterLastOperations } from "./operationValidation";

export const DEFAULT_SCHEDULE: Settings["schedule"] = {
  enabled: false,
  frequency: "daily",
  weekday: null,
  time: "09:00",
  categories: ["userTemp", "browserCache"],
  deleteMode: "recycle",
};

export const DEFAULT_SETTINGS: Settings = {
  schema_version: 1,
  migratedLegacy: false,
  lightTheme: false,
  autoScan: true,
  developerRoots: [],
  exclusions: [],
  rememberHistory: false,
  history: [],
  schedule: DEFAULT_SCHEDULE,
  restorePoints: false,
  restoreMinItems: 50,
  restoreMinBytes: 1024 * 1024 * 1024,
};

const LEGACY_KEYS = {
  light: "light",
  automatic: "automatic",
  history: "cleanarator.history.v1",
} as const;

const MAX_HISTORY = 20;

function readLegacyFromLocalStorage(base: Settings): {
  merged: Settings;
  legacyKeysPresent: string[];
} {
  let legacyHistory: unknown[] = [];
  let hasLegacyHistory = false;
  try {
    const raw = localStorage.getItem(LEGACY_KEYS.history);
    if (raw !== null) {
      const parsed: unknown = JSON.parse(raw);
      if (Array.isArray(parsed)) {
        legacyHistory = filterLastOperations(parsed, MAX_HISTORY);
        hasLegacyHistory = legacyHistory.length > 0;
      }
    }
  } catch {
    hasLegacyHistory = false;
  }

  const lightRaw = localStorage.getItem(LEGACY_KEYS.light);
  const autoRaw = localStorage.getItem(LEGACY_KEYS.automatic);
  const present: string[] = [];
  if (lightRaw !== null) present.push(LEGACY_KEYS.light);
  if (autoRaw !== null) present.push(LEGACY_KEYS.automatic);
  if (localStorage.getItem(LEGACY_KEYS.history) !== null) {
    present.push(LEGACY_KEYS.history);
  }

  const merged: Settings = {
    ...base,
    migratedLegacy: true,
    lightTheme: lightRaw !== null ? lightRaw === "true" : base.lightTheme,
    autoScan: autoRaw !== null ? autoRaw !== "false" : base.autoScan,
    rememberHistory: hasLegacyHistory ? true : base.rememberHistory,
    history: hasLegacyHistory ? legacyHistory : base.history,
  };
  return { merged, legacyKeysPresent: present };
}

interface SettingsState {
  settings: Settings;
  loaded: boolean;
  loading: boolean;
  saving: boolean;
  warning: SettingsWarning | null;
  saveError: boolean;
  lastSavedAt: number | null;
  load: () => Promise<Settings>;
  save: (patch: Partial<Settings>) => Promise<boolean>;
  dismissWarning: () => void;
}

let saveQueue: Promise<unknown> = Promise.resolve();

export const useSettings = create<SettingsState>()((set, get) => ({
  settings: { ...DEFAULT_SETTINGS },
  loaded: false,
  loading: false,
  saving: false,
  warning: null,
  saveError: false,
  lastSavedAt: null,

  load: async () => {
    if (get().loaded) return get().settings;
    if (get().loading) return get().settings;
    set({ loading: true });
    try {
      const result = await loadSettings();
      set({ warning: result.warning });
      let next = result.settings;

      if (!isDemo && !next.migratedLegacy) {
        const { merged, legacyKeysPresent } = readLegacyFromLocalStorage(next);
        try {
          const saved = await saveSettings(merged);
          next = saved;
          // Só limpa localStorage DEPOIS da gravação em disco bem-sucedida.
          for (const key of legacyKeysPresent) {
            localStorage.removeItem(key);
          }
        } catch {
          next = merged;
          set({ saveError: true });
        }
      }

      set({ settings: next, loaded: true, loading: false });
      return next;
    } catch {
      // Backend indisponível não rebenta arranque: usa defaults em memória.
      set({ loading: false, loaded: true, saveError: true });
      return get().settings;
    }
  },

  save: (patch) => {
    const run = saveQueue.then(async (): Promise<boolean> => {
      set({ saving: true });
      const merged: Settings = {
        ...get().settings,
        ...patch,
        schema_version: 1,
        history: (patch.history ?? get().settings.history).slice(0, MAX_HISTORY),
      };
      try {
        const saved = await saveSettings(merged);
        set({
          settings: saved,
          saving: false,
          saveError: false,
          lastSavedAt: Date.now(),
        });
        return true;
      } catch {
        set({ saving: false, saveError: true });
        return false;
      }
    });
    saveQueue = run.then(
      () => undefined,
      () => undefined,
    );
    return run;
  },

  dismissWarning: () => set({ warning: null }),
}));
