// Estado da limpeza do sistema (P-03): duas stores separadas.
//
// 1. `useSystemCleanAnalysis` — cache da última análise por categoria
//    (estado de análise). Não guarda seleção nenhuma.
// 2. `useDeletionPlan` — itens marcados, diálogo de confirmação aberto e
//    operação em curso (estado de seleção). Não faz análise nenhuma.

import { create } from "zustand";
import {
  analyzeSystemClean,
  deleteItems,
  onDeleteProgress,
  type CategoryReport,
  type CleanCategoryId,
  type CleanItem,
  type DeleteItemResult,
} from "../api";

// ---------- 1) Análise (cache da última varredura por categoria) ----------

export type AnalysisStatus = "idle" | "analyzing" | "done" | "error";

interface SystemCleanAnalysisState {
  status: AnalysisStatus;
  /** Relatórios por categoria, na ordem devolvida pelo backend. */
  reports: CategoryReport[];
  /** Marca temporal da última análise concluída (ms). */
  analyzedAt: number | null;
  analyze: () => Promise<void>;
}

export const useSystemCleanAnalysis = create<SystemCleanAnalysisState>()((set) => ({
  status: "idle",
  reports: [],
  analyzedAt: null,
  analyze: async () => {
    set({ status: "analyzing" });
    try {
      const reports = await analyzeSystemClean();
      set({ status: "done", reports, analyzedAt: Date.now() });
    } catch {
      set({ status: "error" });
    }
  },
}));

// ---------- 2) Seleção + plano de eliminação + diálogo ----------

export interface PlanItem extends CleanItem {
  categoryId: CleanCategoryId;
  /** Rótulo PT-PT da categoria, definido por quem constrói o plano. */
  categoryLabel: string;
}

export type DialogPhase = "confirming" | "deleting" | "done";

export interface DeleteProgress {
  done: number;
  total: number;
  path: string;
}

interface DeletionPlanState {
  /** Todos os itens seleccionáveis vindos da última análise. */
  candidates: PlanItem[];
  /** Caminhos marcados (nunca contém itens protegidos). */
  checked: Set<string>;
  /** true enquanto o diálogo transversal está aberto. */
  dialogOpen: boolean;
  /** Título de contexto do diálogo (ex.: "Limpeza do Sistema"). */
  contextTitle: string;
  phase: DialogPhase;
  progress: DeleteProgress | null;
  /** Resultados por item após a operação (fase «done»). */
  results: DeleteItemResult[] | null;
  /** Caminhos efetivamente apagados na última operação (para re-análise). */
  lastDeletedCount: number;

  setCandidates: (items: PlanItem[]) => void;
  toggleItem: (path: string) => void;
  setCategoryChecked: (categoryId: CleanCategoryId, checked: boolean) => void;
  openDialog: (contextTitle: string) => void;
  closeDialog: () => void;
  confirm: () => Promise<void>;
}

export const useDeletionPlan = create<DeletionPlanState>()((set, get) => ({
  candidates: [],
  checked: new Set(),
  dialogOpen: false,
  contextTitle: "",
  phase: "confirming",
  progress: null,
  results: null,
  lastDeletedCount: 0,

  setCandidates: (items) =>
    set({
      candidates: items,
      // Marca por omissão tudo o que é apagável; protegidos ficam de fora.
      checked: new Set(items.filter((item) => !item.protected).map((item) => item.path)),
    }),

  toggleItem: (path) =>
    set((state) => {
      const item = state.candidates.find((candidate) => candidate.path === path);
      if (!item || item.protected) return state;
      const checked = new Set(state.checked);
      if (checked.has(path)) {
        checked.delete(path);
      } else {
        checked.add(path);
      }
      return { checked };
    }),

  setCategoryChecked: (categoryId, value) =>
    set((state) => {
      const checked = new Set(state.checked);
      for (const item of state.candidates) {
        if (item.categoryId !== categoryId || item.protected) continue;
        if (value) {
          checked.add(item.path);
        } else {
          checked.delete(item.path);
        }
      }
      return { checked };
    }),

  openDialog: (contextTitle) =>
    set((state) =>
      state.checked.size === 0 || state.phase === "deleting"
        ? state
        : { dialogOpen: true, phase: "confirming", progress: null, results: null, contextTitle },
    ),

  closeDialog: () =>
    set((state) =>
      state.phase === "deleting" ? state : { dialogOpen: false, results: null, progress: null },
    ),

  confirm: async () => {
    const { candidates, checked, phase } = get();
    if (phase === "deleting") return;
    const targets = candidates.filter((item) => checked.has(item.path) && !item.protected);
    if (targets.length === 0) return;

    set({
      phase: "deleting",
      progress: { done: 0, total: targets.length, path: "" },
      results: null,
    });

    const unlisten = await onDeleteProgress((event) => {
      set({ progress: event });
    });
    try {
      const results = await deleteItems(targets.map((item) => item.path));
      const deletedCount = results.filter((r) => r.status === "deleted").length;
      // Não removemos os candidatos já apagados: a vista re-analisa ao fechar
      // o diálogo e a store é repovoada a partir da análise fresca.
      set({ phase: "done", results, lastDeletedCount: deletedCount });
    } catch {
      // A camada Tauri falhou por completo: nada foi apagado pela nossa mão;
      // devolve a fase ao diálogo para o utilizador poder cancelar.
      set({ phase: "confirming", progress: null });
    } finally {
      unlisten();
    }
  },
}));
