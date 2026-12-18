// Estado da vertente developer (P-03): as pastas raiz escolhidas pelo
// utilizador e o cache da última análise. A seleção e o diálogo de
// confirmação vivem na store partilhada `cleanup.ts` — aqui só há análise.

import { create } from "zustand";
import { analyzeDeveloperCaches, type DeveloperScanReport } from "../api";

export type DeveloperStatus = "idle" | "analyzing" | "done" | "error";

interface DeveloperAnalysisState {
  /** Pastas raiz escolhidas — as únicas que são varridas (FR-08). */
  roots: string[];
  status: DeveloperStatus;
  report: DeveloperScanReport | null;
  addRoots: (paths: string[]) => void;
  removeRoot: (path: string) => void;
  analyze: () => Promise<void>;
}

export const useDeveloperAnalysis = create<DeveloperAnalysisState>()((set, get) => ({
  roots: [],
  status: "idle",
  report: null,

  addRoots: (paths) =>
    set((state) => {
      const roots = [...state.roots];
      for (const path of paths) {
        const trimmed = path.trim();
        if (!trimmed) continue;
        // Caminhos do Windows são insensíveis a maiúsculas: dedupe por isso.
        if (!roots.some((root) => root.toLowerCase() === trimmed.toLowerCase())) {
          roots.push(trimmed);
        }
      }
      // Mudar as pastas invalida a análise anterior: estado volta a "idle".
      return { roots, status: "idle", report: null };
    }),

  removeRoot: (path) =>
    set((state) => ({
      roots: state.roots.filter((root) => root !== path),
      status: "idle",
      report: null,
    })),

  analyze: async () => {
    const roots = get().roots;
    // Sem pastas escolhidas, nunca se analisa — nem o disco inteiro por defeito.
    if (roots.length === 0) return;
    set({ status: "analyzing" });
    try {
      const report = await analyzeDeveloperCaches(roots);
      set({ status: "done", report });
    } catch {
      set({ status: "error" });
    }
  },
}));