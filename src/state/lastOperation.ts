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
  history: LastOperation[];
  operation: LastOperation | null;
  select: (operation: LastOperation) => void;
  record: (operation: LastOperation) => void;
}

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
  : [];
export const useLastOperation = create<LastOperationState>()((set) => ({
  history,
  operation: history[0] ?? null,
  select: (operation) => set({ operation }),
  record: (operation) =>
    set((s) => ({ operation, history: [operation, ...s.history] })),
}));
