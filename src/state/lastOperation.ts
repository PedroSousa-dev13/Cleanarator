// Estado da última operação de limpeza (P-03, estado de operação): o
// relatório da vista Relatório lê daqui. É gravado depois de cada operação
// concluída — no diálogo transversal (limpeza do sistema/developer) e na
// remoção de resíduos da vista Programas — e sobrevive ao fecho do diálogo.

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
  operation: LastOperation | null;
  record: (operation: LastOperation) => void;
}

export const useLastOperation = create<LastOperationState>()((set) => ({
  operation: null,
  record: (operation) => set({ operation }),
}));