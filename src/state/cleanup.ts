// Estado da limpeza do sistema (P-03): duas stores separadas.
//
// 1. `useSystemCleanAnalysis` — cache da última análise por categoria
//    (estado de análise). Não guarda seleção nenhuma.
// 2. `useDeletionPlan` — itens marcados, diálogo de confirmação aberto e
//    operação em curso (estado de seleção). Não faz análise nenhuma.

import { create } from "zustand";
import {
  analyzeSystemClean,
  deleteDockerBuildCache,
  deleteDockerImages,
  deleteItems,
  deleteRegistryResiduals,
  onDeleteProgress,
  registryTargetPath,
  runElevatedDelete,
  type CategoryReport,
  type CleanItem,
  type DeleteItemResult,
  type DeleteMode,
  type DevRemoval,
  type RegistryTarget,
  type RestorePointStatus,
} from "../api";
import { DELETE_DIALOG_MESSAGES } from "../i18n/messages";
import { useLastOperation, type LastOperation } from "./lastOperation";
import { useDiskScan } from "./disk";
import { useSettings } from "./settings";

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

export const useSystemCleanAnalysis = create<SystemCleanAnalysisState>()(
  (set) => ({
    status: "idle",
    reports: [],
    analyzedAt: null,
    analyze: async () => {
      if (useSystemCleanAnalysis.getState().status === "analyzing") return;
      set({ status: "analyzing" });
      try {
        const reports = await analyzeSystemClean();
        set({ status: "done", reports, analyzedAt: Date.now() });
      } catch {
        set({ status: "error" });
      }
    },
  }),
);

// ---------- 2) Seleção + plano de eliminação + diálogo ----------

export interface PlanItem extends Omit<CleanItem, "requiresAdmin"> {
  /**
   * Categoria do item — id da categoria de limpeza do sistema ou tipo de
   * artefacto developer. Serve de chave para a seleção por grupo.
   */
  categoryId: string;
  /** M0.1: true quando a remoção real precisa de administrador (lote UAC). */
  requiresAdmin?: boolean;
  /** Rótulo PT-PT da categoria, definido por quem constrói o plano. */
  categoryLabel: string;
  /**
   * Como o item pode ser removido (artefactos developer). Em falta =
   * sistema de ficheiros, como os itens de limpeza do sistema.
   */
  removal?: DevRemoval;
  /** true para itens de registo (a UI mostra a nota de cópia `.reg`). */
  registry?: boolean;
  /** M2.1: alvo tipado (chave ou valor `Run`/`RunOnce`) quando é registo. */
  registryTarget?: RegistryTarget | null;
}

/**
 * Um item do plano só é apagável quando não é protegido pela blocklist e o
 * seu modo de remoção não o marca como não apagável (ex.: volume Docker).
 */
export function isDeletablePlanItem(item: PlanItem): boolean {
  return !item.protected && !item.excluded && item.removal?.code !== "notRemovable";
}

export function needsPermanentMode(item: PlanItem): boolean {
  return item.categoryId === "recycleBin" || /(^|[\\/])\$recycle\.bin([\\/]|$)/i.test(item.path);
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
  /** Modo de remoção (M0.2) — predefinição Reciclagem ao abrir o diálogo. */
  mode: DeleteMode;
  /** Checkbox extra obrigatória quando `mode === "permanent"`. */
  permanentConfirmed: boolean;
  progress: DeleteProgress | null;
  /** Resultados por item após a operação (fase «done»). */
  results: DeleteItemResult[] | null;
  /** M6.1: resultado do ponto de restauro (quando pedido ao lote elevado). */
  restorePoint: RestorePointStatus | null;
  /** M6.1: operação grande marcada externamente (ex.: lote de desinstalação). */
  largeBatch: boolean;
  /** Caminhos efetivamente apagados na última operação (para re-análise). */
  lastDeletedCount: number;

  setCandidates: (items: PlanItem[], preselect?: boolean) => void;
  toggleItem: (path: string) => void;
  setCategoryChecked: (categoryId: string, checked: boolean) => void;
  setMode: (mode: DeleteMode) => void;
  setPermanentConfirmed: (value: boolean) => void;
  /** M6.1: marcar o próximo diálogo como operação grande (batch uninstall). */
  requestRestorePointForLargeBatch: (value: boolean) => void;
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
  mode: "recycle",
  permanentConfirmed: false,
  progress: null,
  results: null,
  restorePoint: null,
  largeBatch: false,
  lastDeletedCount: 0,

  setCandidates: (input, preselect = true) => {
    const items = [...new Map(input.map((item) => [item.path, item])).values()];
    set({
      candidates: items,
      // A Reciclagem exige uma escolha explícita.
      checked: new Set(
        items
          .filter(
            (item) =>
              preselect && isDeletablePlanItem(item) && item.categoryId !== "recycleBin",
          )
          .map((item) => item.path),
      ),
    });
  },

  toggleItem: (path) =>
    set((state) => {
      const item = state.candidates.find(
        (candidate) => candidate.path === path,
      );
      if (!item || !isDeletablePlanItem(item)) return state;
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
        if (item.categoryId !== categoryId || !isDeletablePlanItem(item))
          continue;
        if (value) {
          checked.add(item.path);
        } else {
          checked.delete(item.path);
        }
      }
      return { checked };
    }),

  setMode: (mode) => set({ mode, permanentConfirmed: false }),
  setPermanentConfirmed: (value) => set({ permanentConfirmed: value }),
  requestRestorePointForLargeBatch: (value) => set({ largeBatch: value }),

  openDialog: (contextTitle) =>
    set((state) =>
      state.checked.size === 0 || state.phase === "deleting"
        ? state
        : {
            dialogOpen: true,
            phase: "confirming",
            // Predefinição segura (M0.2): Reciclagem em cada nova operação.
            mode: "recycle",
            permanentConfirmed: false,
            progress: null,
            results: null,
            restorePoint: null,
            contextTitle,
          },
    ),

  closeDialog: () => {
    const { phase, results, mode } = get();
    const { trail, browse } = useDiskScan.getState();
    if (phase === "done" && mode !== "simulate" && trail.length && results?.some(
      ({ status }) => status === "deleted" || status === "recycled" || status === "notFound",
    )) {
      void browse(trail);
    }
    set((state) =>
      state.phase === "deleting"
        ? state
        : {
            dialogOpen: false,
            phase: "confirming",
            results: null,
            progress: null,
            restorePoint: null,
            largeBatch: false,
          },
    );
  },

  confirm: async () => {
    const { candidates, checked, phase, contextTitle, mode, permanentConfirmed } =
      get();
    if (!get().dialogOpen || phase !== "confirming") return;
    if (mode === "permanent" && !permanentConfirmed) return;
    // Só o confirmado e apagável: protegidos e não apagáveis nunca saem daqui.
    const targets = candidates.filter(
      (item) => checked.has(item.path) && isDeletablePlanItem(item),
    );
    if (targets.length === 0 || (mode === "recycle" && targets.some(needsPermanentMode))) return;

    // M0.1: itens "Requer administrador" (só fora de Simulação) são agrupados
    // num ÚNICO job elevado → um único aviso UAC para todo o lote.
    const adminEligible =
      mode === "simulate" ? [] : targets.filter((item) => item.requiresAdmin);
    const localItems =
      mode === "simulate"
        ? targets
        : targets.filter((item) => !item.requiresAdmin);

    const filesystem = localItems.filter(
      (item) =>
        !item.registryTarget &&
        item.removal?.code !== "dockerImage" &&
        item.removal?.code !== "dockerBuildCache",
    );
    const registry = localItems.filter((item) => item.registryTarget);
    const dockerImages = localItems.filter(
      (item) => item.removal?.code === "dockerImage",
    );
    const dockerBuildCache = localItems.filter(
      (item) => item.removal?.code === "dockerBuildCache",
    );
    const adminPaths = adminEligible
      .filter((item) => !item.registryTarget)
      .map((item) => item.path);
    const adminRegistry = adminEligible
      .filter((item) => item.registryTarget)
      .map((item) => item.registryTarget!);

    set({
      phase: "deleting",
      progress: { done: 0, total: targets.length, path: "" },
      results: null,
    });

    const unlisten = await onDeleteProgress((event) => {
      set({ progress: event });
    }).catch(() => () => {});
    try {
      async function execute(
        items: PlanItem[],
        run: (items: PlanItem[]) => Promise<DeleteItemResult[]>,
      ): Promise<DeleteItemResult[]> {
        if (!items.length) return [];
        try {
          return await run(items);
        } catch {
          // Sem string inline PT: a UI mostra DELETE_STATUS_MESSAGES.failed.
          return items.map(({ path }) => ({
            path,
            status: "failed",
            freedBytes: 0,
            sizeBytes: 0,
            detail: null,
          }));
        }
      }
      async function executeElevated(): Promise<{ results: DeleteItemResult[]; restorePoint: RestorePointStatus | null }> {
        if (!adminPaths.length && !adminRegistry.length) return { results: [], restorePoint: null };
        try {
          const settings = useSettings.getState().settings;
          const totalBytes = targets.reduce((sum, item) => sum + (item.sizeBytes || 0), 0);
          const isLarge =
            get().largeBatch ||
            targets.length > (settings.restoreMinItems ?? 50) ||
            totalBytes > (settings.restoreMinBytes ?? 1024 * 1024 * 1024);
          // M6.1: cria ponto de restauro apenas no mesmo job elevado (1 UAC).
          const restorePoint =
            mode !== "simulate" && settings.restorePoints && isLarge
              ? { description: DELETE_DIALOG_MESSAGES.restorePointDescription(contextTitle) }
              : null;
          const out = await runElevatedDelete(
            adminPaths,
            adminRegistry,
            mode,
            restorePoint,
          );
          return { results: out.results, restorePoint: out.restorePoint ?? null };
        } catch {
          const all = [
            ...adminPaths,
            ...adminRegistry.map((target) => registryTargetPath(target)),
          ];
          return {
            results: all.map((path) => ({
              path,
              status: "failed",
              freedBytes: 0,
              sizeBytes: 0,
              detail: null,
            })),
            restorePoint: null,
          };
        }
      }
      const [filesystemResults, registryResults, dockerResults, dockerBuildResults, elevated] =
        await Promise.all([
        execute(filesystem, (items) =>
          deleteItems(
            items.map((item) => item.path),
            mode,
          ),
        ),
        execute(registry, (items) =>
          deleteRegistryResiduals(
            items.map((item) => item.registryTarget!),
            mode,
          ),
        ),
        execute(dockerImages, (items) =>
          deleteDockerImages(
            items.map((item) => item.path),
            mode,
          ),
        ),
        execute(dockerBuildCache, (items) =>
          deleteDockerBuildCache(
            items.map((item) => item.path),
            mode,
          ),
        ),
        executeElevated(),
      ]);
      const results = [
        ...filesystemResults,
        ...registryResults,
        ...dockerResults,
        ...dockerBuildResults,
        ...elevated.results,
      ];
      const deletedCount = results.filter((r) => r.status === "deleted" || r.status === "recycled").length;
      useLastOperation
        .getState()
        .record(buildOperation(contextTitle, targets, results), mode === "simulate");
      set({ phase: "done", results, restorePoint: elevated.restorePoint, lastDeletedCount: deletedCount });
    } catch {
      const results = targets.map(({ path }) => ({
        path,
        status: "failed" as const,
        freedBytes: 0,
        sizeBytes: 0,
        detail: null,
      }));
      useLastOperation
        .getState()
        .record(buildOperation(contextTitle, targets, results), mode === "simulate");
      set({ phase: "done", results, lastDeletedCount: 0 });
    } finally {
      unlisten();
    }
  },
}));

/** Constrói o registo da última operação (FR-15) juntando os resultados do
 * executor com a categoria de cada item no plano confirmado. */
function buildOperation(
  source: string,
  targets: PlanItem[],
  results: DeleteItemResult[],
): LastOperation {
  const categoryByPath = new Map(
    targets.map((item) => [item.path, item.categoryLabel]),
  );
  return {
    finishedAt: Date.now(),
    source,
    items: results.map((result) => ({
      category:
        categoryByPath.get(result.path) ??
        DELETE_DIALOG_MESSAGES.reportOtherCategory,
      path: result.path,
      freedBytes: result.freedBytes,
      sizeBytes: result.sizeBytes,
      status: result.status,
      reason: result.reason ?? null,
      detail: result.detail ?? null,
    })),
  };
}
