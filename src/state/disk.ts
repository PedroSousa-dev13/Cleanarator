// M4.1 — Análise de disco em segundo plano: o estado vive numa store global
// para que trocar de página não cancele o varrimento no Rust nem descarte o
// resultado. `cancel()` só é chamado pelo botão explícito «Cancelar»; iniciar
// uma nova análise substitui automaticamente a anterior via `SCAN_ID`.

import { create } from "zustand";
import {
  analyzeDisk,
  cancelDiskScan,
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
  scan: async (paths) => {
    const path = paths[paths.length - 1];
    const id = get().seq + 1;
    set({ seq: id, loading: path, error: "" });
    try {
      const result = await analyzeDisk(path);
      if (get().seq === id) {
        set({ report: result, trail: paths, loading: "", error: "" });
      }
    } catch {
      if (get().seq === id) {
        set({ loading: "", error: DISK_MESSAGES.scanError });
      }
    }
  },
  cancel: async () => {
    const id = get().seq + 1;
    set({ seq: id, loading: "", error: "" });
    try {
      await cancelDiskScan();
    } catch {
      if (get().seq === id) set({ error: DISK_MESSAGES.cancelError });
    }
  },
  setError: (message) => set({ error: message }),
}));
