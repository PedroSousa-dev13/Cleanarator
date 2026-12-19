// Vista ativa (P-04): store partilhada para que o conteúdo das vistas
// (dashboard, relatório) possa navegar sem prop drilling. A sidebar e o App
// leem/do mesmo sítio.

import { create } from "zustand";
import type { ViewId } from "./navigation";

interface CurrentViewState {
  current: ViewId;
  setCurrent: (view: ViewId) => void;
}

export const useCurrentView = create<CurrentViewState>()((set) => ({
  current: "dashboard",
  setCurrent: (current) => set({ current }),
}));