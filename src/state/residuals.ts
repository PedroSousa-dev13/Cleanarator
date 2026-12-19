// Cache da última detecção de resíduos de desinstalação (P-03, estado de
// análise): a detecção corre por programa na vista Programas; aqui guarda-se
// a mais recente para o Dashboard somar a categoria «Resíduos de
// desinstalação». Não há análise global de resíduos — o disco inteiro nunca
// é varrido por defeito.

import { create } from "zustand";
import type { Residual } from "../api";

interface ResidualAnalysisState {
  /** true depois da primeira detecção concluída. */
  detected: boolean;
  /** Nome do programa da última detecção. */
  programName: string | null;
  items: Residual[];
  /** Marca temporal da última detecção concluída (ms). */
  detectedAt: number | null;
  record: (programName: string, items: Residual[]) => void;
}

export const useResidualAnalysis = create<ResidualAnalysisState>()((set) => ({
  detected: false,
  programName: null,
  items: [],
  detectedAt: null,
  record: (programName, items) =>
    set({ detected: true, programName, items, detectedAt: Date.now() }),
}));