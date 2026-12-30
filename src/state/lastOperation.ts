// Estado da última operação de limpeza (P-03, estado de operação): o
// relatório da vista Relatório lê daqui. A persistência local passou para
// `%APPDATA%\Cleanarator\settings.json` via `settings.ts` (M0.3) — nunca para
// localStorage diretamente.

import { isDemo } from "../api";
import { create } from "zustand";
import type { DeleteReason, DeleteStatus } from "../api";
import { useSettings } from "./settings";

export interface LastOperationItem {
  /** Categoria do item em PT-PT (ex.: «%TEMP% do utilizador», «node_modules»). */
  category: string;
  path: string;
  freedBytes: number;
  /** Bytes medidos (para reciclado/simulado, onde `freedBytes` é 0). */
  sizeBytes?: number;
  status: DeleteStatus;
  /** Código tipado de motivo (fallback Reciclagem, UAC, cópia .reg, exclusão). */
  reason?: DeleteReason | null;
  /** Motivo adicional do executor (ex.: stderr da CLI Docker ou caminho do .reg). */
  detail: string | null;
}

export interface LastOperation {
  finishedAt: number;
  source: string;
  items: LastOperationItem[];
}

interface LastOperationState {
  remember: boolean;
  changeRetention: (remember: boolean) => void;
  storageError: boolean;
  history: LastOperation[];
  operation: LastOperation | null;
  select: (operation: LastOperation) => void;
  record: (operation: LastOperation, simulated?: boolean) => void;
  applyFromSettings: (rememberHistory: boolean, history: LastOperation[]) => void;
}

const limit = 20;
const demoHistory: LastOperation[] = [
  ["Limpeza do sistema", 1830, "Cache do navegador", 36],
  ["Desinstalação de Skype", 0, "Skype", 180],
  ["Limpeza Developer", 3250, "node_modules", 1590],
].map(([source, mb, path, minutes]) => ({
  source: String(source),
  finishedAt: Date.now() - Number(minutes) * 60000,
  items: [
    {
      category: String(source),
      path: String(path),
      freedBytes: Number(mb) * 1024 ** 2,
      sizeBytes: Number(mb) * 1024 ** 2,
      status: "deleted",
      detail: null,
    },
  ],
}));

export const useLastOperation = create<LastOperationState>()((set, get) => ({
  history: isDemo ? demoHistory : [],
  remember: false,
  storageError: false,
  changeRetention: (remember) => {
    set({ remember, storageError: false });
    if (isDemo) return;
    const patch = remember
      ? { rememberHistory: true, history: get().history }
      : { rememberHistory: false, history: [] };
    void useSettings
      .getState()
      .save(patch)
      .then((ok) => {
        if (!ok) set({ storageError: true });
      });
  },
  operation: (isDemo ? demoHistory : [])[0] ?? null,
  select: (operation) => set({ operation }),
  record: (operation, simulated = false) => {
    const nextHistory = [operation, ...get().history].slice(0, limit);
    set({ operation, history: nextHistory, storageError: false });
    if (get().remember && !isDemo && !simulated) {
      void useSettings
        .getState()
        .save({ history: nextHistory })
        .then((ok) => {
          if (!ok) set({ storageError: true });
        });
    }
  },
  applyFromSettings: (rememberHistory, historyItems) =>
    set({
      remember: rememberHistory,
      history: historyItems.slice(0, limit),
      operation: historyItems[0] ?? null,
    }),
}));
