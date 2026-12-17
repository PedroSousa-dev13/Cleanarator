export type ViewId =
  | "dashboard"
  | "programas"
  | "sistema"
  | "developer"
  | "relatorio";

export type View = {
  label: string;
  lede: string;
  empty: string;
};

export const VIEW_IDS: ViewId[] = [
  "dashboard",
  "programas",
  "sistema",
  "developer",
  "relatorio",
];

export const VIEWS: Record<ViewId, View> = {
  dashboard: {
    label: "Dashboard",
    lede: "Espaço recuperável no teu computador. Nada é apagado sem confirmação.",
    empty: "Sem análises. As categorias de espaço recuperável aparecem aqui na etapa 7.",
  },
  programas: {
    label: "Programas Instalados",
    lede: "Desinstala com remoção de resíduos, como no Revo Uninstaller.",
    empty: "A lista de programas instalados aparece aqui na etapa 3.",
  },
  sistema: {
    label: "Limpeza do Sistema",
    lede: "Temporários e caches, à la BleachBit — vês tudo antes de apagar.",
    empty: "As categorias de temporários e caches aparecem aqui na etapa 5.",
  },
  developer: {
    label: "Limpeza Developer",
    lede: "Caches de build em pastas que tu escolhes — nunca uma varredura do disco inteiro.",
    empty: "Os caches de build detetados aparecem aqui na etapa 6.",
  },
  relatorio: {
    label: "Relatório",
    lede: "Espaço libertado pela última operação de limpeza.",
    empty: "Ainda sem operações de limpeza. O relatório aparece aqui na etapa 7.",
  },
};