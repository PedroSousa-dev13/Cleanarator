import {
  LayoutDashboard,
  PackageMinus,
  BrushCleaning,
  ChartPie,
  SquareTerminal,
  History,
  Settings,
  Boxes,
  ArrowDownWideNarrow,
  CalendarDays,
  Globe,
  Trash2,
  HardDrive,
  Files,
  FolderCode,
  Container,
  FileSpreadsheet,
  ListChecks,
  SlidersHorizontal,
  ShieldCheck,
  Layers,
  Grid2X2,
  Archive,
} from "lucide-react";

export const VIEWS = {
  dashboard: {
    label: "Visão geral",
    icon: LayoutDashboard,
    sections: [
      {
        id: "overview",
        icon: LayoutDashboard,
        label: "Painel",
        hint: "Atualiza a análise do sistema, consulta o armazenamento e a atividade recente.",
      },
    ],
  },
  programas: {
    label: "Desinstalador",
    icon: PackageMinus,
    sections: [
      {
        id: "installed",
        icon: Boxes,
        label: "Instalados",
        hint: "Pesquisa por nome, editora ou versão. Seleciona um programa para ver resíduos ou desinstalar.",
      },
      {
        id: "size",
        icon: ArrowDownWideNarrow,
        label: "Por tamanho",
        hint: "Compara programas com tamanho estimado conhecido, do maior para o menor.",
      },
      {
        id: "date",
        icon: CalendarDays,
        label: "Por data",
        hint: "Consulta os programas com data de instalação conhecida, dos mais recentes aos mais antigos.",
      },
    ],
  },
  sistema: {
    label: "Limpeza do sistema",
    icon: BrushCleaning,
    sections: [
      {
        id: "all",
        icon: Layers,
        label: "Todas",
        hint: "Revê as categorias e os ficheiros antes de confirmar a limpeza.",
      },
      {
        id: "userTemp",
        icon: Files,
        label: "Temporários",
        hint: "Revê os ficheiros temporários da tua conta de utilizador.",
      },
      {
        id: "browserCache",
        icon: Globe,
        label: "Navegadores",
        hint: "Fecha o Chrome, Edge, Brave e Firefox antes de limpar as caches.",
      },
      {
        id: "recycleBin",
        icon: Trash2,
        label: "Reciclagem",
        hint: "Seleciona apenas o que já não precisas de recuperar. A eliminação é permanente.",
      },
      {
        id: "windows",
        icon: HardDrive,
        label: "Windows",
        hint: "Consulta temporários protegidos e atualizações nas definições de armazenamento do Windows.",
      },
    ],
  },
  disco: {
    label: "Análise de disco",
    icon: ChartPie,
    sections: [
      {
        id: "map",
        icon: Grid2X2,
        label: "Mapa de pastas",
        hint: "Analisa uma unidade ou pasta e abre os blocos do mapa. A análise é só de leitura.",
      },
      {
        id: "files",
        icon: Files,
        label: "Maiores ficheiros",
        hint: "Localiza os 100 maiores ficheiros na unidade ou pasta analisada.",
      },
    ],
  },
  developer: {
    label: "Developer",
    icon: SquareTerminal,
    sections: [
      {
        id: "tools",
        icon: Archive,
        label: "Caches globais",
        hint: "Compara as caches de Rust/Cargo, npm, pnpm, Yarn, Python/pip, Java/Gradle e .NET/NuGet.",
      },
      {
        id: "projects",
        icon: FolderCode,
        label: "Projetos",
        hint: "Compara compilações e dependências por projeto: target, node_modules, .next e __pycache__.",
      },
      {
        id: "docker",
        icon: Container,
        label: "Docker",
        hint: "Revê imagens órfãs e volumes não utilizados. Os volumes são só de leitura.",
      },
    ],
  },
  relatorio: {
    label: "Histórico",
    icon: History,
    sections: [
      {
        id: "report",
        icon: FileSpreadsheet,
        label: "Relatório",
        hint: "Consulta os totais por categoria, falhas e cópias do registo ou exporta um CSV.",
      },
      {
        id: "items",
        icon: ListChecks,
        label: "Detalhes",
        hint: "Confere o caminho, o estado e o espaço libertado por cada item da operação.",
      },
    ],
  },
  settings: {
    label: "Definições",
    icon: Settings,
    sections: [
      {
        id: "general",
        icon: SlidersHorizontal,
        label: "Geral",
        hint: "Configura o tema claro ou escuro e a análise automática ao iniciar.",
      },
      {
        id: "privacy",
        icon: ShieldCheck,
        label: "Privacidade",
        hint: "Gere a conservação do histórico local e consulta a localização das cópias de segurança.",
      },
    ],
  },
} as const;
export type ViewId = keyof typeof VIEWS;
export type SectionId = (typeof VIEWS)[ViewId]["sections"][number]["id"];
export const GROUPS = [
  { label: "", views: ["dashboard"] },
  { label: "Manutenção", views: ["programas", "sistema"] },
  { label: "Espaço em disco", views: ["disco", "developer"] },
  { label: "Gestão", views: ["relatorio", "settings"] },
] as const satisfies readonly { label: string; views: readonly ViewId[] }[];
