// M5.1 — Limpeza por aplicação: cache da última análise (mesmo padrão de
// `useSystemCleanAnalysis`). A seleção e a confirmação usam a store
// transversal `useDeletionPlan` (src/state/cleanup.ts) — nada de estado
// de remoção paralelo.

import { create } from "zustand";
import { analyzeAppCleanup, type AppCleanupReport } from "../api";

export type AppCleanupStatus = "idle" | "analyzing" | "done" | "error";

interface AppCleanupAnalysisState {
  status: AppCleanupStatus;
  report: AppCleanupReport | null;
  /** Marca temporal da última análise concluída (ms). */
  analyzedAt: number | null;
  analyze: () => Promise<void>;
}

export const useAppCleanupAnalysis = create<AppCleanupAnalysisState>()((set) => ({
  status: "idle",
  report: null,
  analyzedAt: null,
  analyze: async () => {
    if (useAppCleanupAnalysis.getState().status === "analyzing") return;
    set({ status: "analyzing" });
    try {
      const report = await analyzeAppCleanup();
      set({ status: "done", report, analyzedAt: Date.now() });
    } catch {
      set({ status: "error" });
    }
  },
}));