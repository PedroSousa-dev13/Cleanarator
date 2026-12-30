// M4.1 — Análise de disco em segundo plano: o estado vive numa store global
// para que trocar de página não cancele o varrimento no Rust nem descarte o
// resultado. `cancel()` só é chamado pelo botão explícito «Cancelar»; cada
// análise tem um token (`seq`) monotónico que impede um cancelamento atrasado
// de interromper uma análise mais recente.

import { create } from "zustand";
import {
  analyzeDisk,
  cancelDiskScan,
  openDiskFolder,
  type DiskReport,
} from "../api";
import { DISK_MESSAGES } from "../i18n/messages";

interface DiskScanState {
  report: DiskReport | null;
  trail: string[];
  /** Caminho em análise; vazio quando não há varrimento ativo. */
  loading: string;
  error: string;
  /** Sequência local: só o resultado mais recente atualiza a store. */
  seq: number;
  snapshot: number;
  opening: boolean;
  scannedAt: number;
  browse: (paths: string[]) => Promise<void>;
  scan: (paths: string[]) => Promise<void>;
  cancel: () => Promise<void>;
  setError: (message: string) => void;
}

export const useDiskScan = create<DiskScanState>()((set, get) => ({
  report: null,
  trail: [],
  loading: "",
  error: "",
  seq: 0,
  snapshot: 0,
  scannedAt: 0,
  opening: false,
  browse: async (paths) => {
    const { loading, snapshot, seq } = get();
    const path = paths[paths.length - 1];
    if (!path || !snapshot || loading) return;
    const id = seq + 1;
    set({ seq: id, opening: true, error: "" });
    try {
      const report = await openDiskFolder(path, snapshot);
      if (get().seq === id) set({ report, trail: paths, opening: false });
    } catch (error) {
      if (get().seq !== id) return;
      // Uma limpeza noutra vista pode ter removido a pasta aberta.
      const missing = typeof error === "object" && error !== null && "code" in error && error.code === "notFound";
      if (missing && paths.length > 1) {
        await get().browse(paths.slice(0, -1));
      } else if (missing) {
        set({ report: null, trail: [], snapshot: 0, scannedAt: 0, opening: false, error: DISK_MESSAGES.snapshotError });
      } else {
        set({ opening: false, error: DISK_MESSAGES.snapshotError });
      }
    }
  },
  scan: async (paths) => {
    const path = paths[0];
    if (!path) return;
    const id = get().seq + 1;
    set({ seq: id, loading: path, opening: false, error: "" });
    try {
      const result = await analyzeDisk(path, id);
      if (get().seq === id) {
        set({ report: result, trail: [path], snapshot: id, scannedAt: Date.now(), loading: "", error: "" });
        if (paths.length > 1) await get().browse(paths);
      }
    } catch (err) {
      if (get().seq !== id) return;
      // Cancelamento explícito ou substituição por análise mais recente não é erro.
      const code =
        typeof err === "object" && err !== null && "code" in err
          ? (err as { code?: unknown }).code
          : err;
      const wasCancelled = code === "cancelled";
      set({ loading: "", error: wasCancelled ? "" : DISK_MESSAGES.scanError });
    }
  },
  cancel: async () => {
    if (!get().loading) return;
    const activeId = get().seq;
    const id = activeId + 1;
    set({ seq: id, loading: "", error: "" });
    if (activeId === 0) return;
    try {
      await cancelDiskScan(activeId);
    } catch {
      if (get().seq === id) set({ error: DISK_MESSAGES.cancelError });
    }
  },
  setError: (message) => set({ error: message }),
}));
