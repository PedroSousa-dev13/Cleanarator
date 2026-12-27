// Estado da última operação de limpeza (P-03, estado de operação): o
// relatório da vista Relatório lê daqui. É gravado depois de cada operação
// concluída — no diálogo transversal (limpeza do sistema/developer) e na
// remoção de resíduos da vista Programas — e sobrevive ao fecho do diálogo.

import { isDemo } from "../api";
import { create } from "zustand";
import type { DeleteStatus } from "../api";

export interface LastOperationItem {
  /** Categoria do item em PT-PT (ex.: «%TEMP% do utilizador», «node_modules»). */
  category: string;
  path: string;
  freedBytes: number;
  status: DeleteStatus;
  /** Motivo adicional do executor (ex.: stderr da CLI Docker), quando existir. */
  detail: string | null;
}

export interface LastOperation {
  /** Marca temporal da conclusão (ms) — formatada na apresentação. */
  finishedAt: number;
  /** Origem da operação (ex.: «Limpeza do Sistema»). */
  source: string;
  items: LastOperationItem[];
}

interface LastOperationState {
  remember: boolean;
  changeRetention: (remember: boolean) => void;
  storageError: string | null;
  history: LastOperation[];
  operation: LastOperation | null;
  select: (operation: LastOperation) => void;
  record: (operation: LastOperation) => void;
}

const historyKey = "cleanarator.history.v1";
const limit = 20;

function readHistory(): LastOperation[] | null {
  if (isDemo) return null;
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(historyKey) ?? "null");
    if (Array.isArray(saved) && saved.every(op =>
      typeof op?.source === "string" && Number.isFinite(op.finishedAt) &&
      Array.isArray(op.items) && op.items.every((item: LastOperationItem) =>
        typeof item?.path === "string" && typeof item.category === "string" &&
        Number.isFinite(item.freedBytes) && (item.detail === null || typeof item.detail === "string") &&
        ["deleted", "protected", "permissionDenied", "inUse", "notFound", "failed"].includes(item.status)
      ))) return saved.slice(0, limit);
  } catch { return null; }
  return null;
}

function saveHistory(operations: LastOperation[] | null) {
  try {
    if (operations === null) localStorage.removeItem(historyKey);
    else localStorage.setItem(historyKey, JSON.stringify(operations.slice(0, limit)));
    return null;
  } catch {
    return "Não foi possível atualizar o histórico guardado. Verifica o espaço disponível.";
  }
}

const saved = readHistory();
const history: LastOperation[] = isDemo
  ? [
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
          status: "deleted",
          detail: null,
        },
      ],
    }))
  : saved ?? [];
export const useLastOperation = create<LastOperationState>()((set) => ({
  history,
  remember: saved !== null,
  storageError: null,
  changeRetention: (remember) => set((s) => {
    if (isDemo) return s;
    const storageError = saveHistory(remember ? s.history : null);
    return storageError ? { storageError } : { remember, storageError };
  }),
  operation: history[0] ?? null,
  select: (operation) => set({ operation }),
  record: (operation) =>
    set((s) => {
      const history = [operation, ...s.history];
      return { operation, history, storageError: s.remember ? saveHistory(history) : null };
    }),
}));
