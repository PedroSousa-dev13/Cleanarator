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
  AppWindow,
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
        hint: "Temporários do Windows e Windows Update exigem administrador (elevação UAC por lote).",
      },
    ],
  },
  apps: {
    label: "Limpeza por aplicação",
    icon: AppWindow,
    sections: [
      {
        id: "all",
        icon: AppWindow,
        label: "Aplicações",
        hint: "Caches de aplicações conhecidas (Discord, Teams, Slack, Spotify, Steam, Adobe, VS Code, Chrome, Edge, Brave, Chromium e Firefox). Fecha as apps antes de limpar — nada é apagado sem confirmação.",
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
        hint: "Analisa uma unidade ou pasta: clica num bloco para entrar, ou marca-o com a checkbox para limpar com confirmação.",
      },
      {
        id: "files",
        icon: Files,
        label: "Maiores ficheiros",
        hint: "Localiza os 100 maiores ficheiros na unidade ou pasta analisada e seleciona os que queres limpar.",
      },
      {
        id: "types",
        icon: Layers,
        label: "Tipos de ficheiro",
        hint: "Vídeo, imagens, ISOs, arquivos, dumps de memória, áudio, documentos, código e executáveis.",
      },
      {
        id: "compare",
        icon: History,
        label: "Comparar scans",
        hint: "Compara dois resumos guardados e mostra o que cresceu entre varrimentos.",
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
        hint: "Compara caches de Rust/Cargo, Node, Python, Java, Go, PHP, .NET, Playwright e modelos de IA.",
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
      {
        id: "wsl",
        icon: HardDrive,
        label: "WSL / Docker",
        hint: "Compacta discos virtuais WSL e do Docker Desktop (nunca os apaga) com administrador.",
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
        hint: "Gere a conservação do histórico local e exporta diagnóstico para suporte.",
      },
      {
        id: "exclusions",
        icon: SlidersHorizontal,
        label: "Exclusões",
        hint: "Protege pastas, ficheiros ou chaves de registo que nunca devem ser removidos.",
      },
      {
        id: "schedule",
        icon: CalendarDays,
        label: "Agendamento",
        hint: "Programa uma limpeza automática segura (opt-in) e consulta o último relatório.",
      },
    ],
  },
} as const;
export type ViewId = keyof typeof VIEWS;
export type SectionId = (typeof VIEWS)[ViewId]["sections"][number]["id"];
export const GROUPS = [
  { label: "", views: ["dashboard"] },
  { label: "Manutenção", views: ["programas", "sistema", "apps"] },
  { label: "Espaço em disco", views: ["disco", "developer"] },
  { label: "Gestão", views: ["relatorio", "settings"] },
] as const satisfies readonly { label: string; views: readonly ViewId[] }[];
