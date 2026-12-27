import type {
  CleanCategoryId,
  DeleteStatus,
  DevArtifactType,
  DevNotRemovableReason,
  DockerUnavailableReason,
  InventoryErrorCode,
  ScanErrorCode,
  UninstallStatus,
  UninstallFailure,
  ResidualType,
} from "../api";

// PT-PT por chave (proposta da arquitetura, secção 5). Os códigos vêm do Rust
// e são mapeados aqui — nada de texto do sistema em inglês na interface.
export const DELETE_STATUS_MESSAGES: Record<DeleteStatus, string> = {
  deleted: "Item apagado.",
  protected: "Caminho protegido do Windows — nunca é apagado.",
  permissionDenied: "Sem permissão para apagar.",
  inUse: "Em uso por outro programa.",
  notFound: "Já não existe.",
  failed: "Não foi possível apagar.",
};

export const INVENTORY_ERROR_MESSAGES: Record<InventoryErrorCode, string> = {
  accessDenied: "Sem permissão para ler o registo de programas instalados.",
  io: "Não foi possível ler o registo de programas instalados.",
};

// Textos do ecrã Programas Instalados (etapa 3).
export const PROGRAMS_MESSAGES = {
  loading: "A ler os programas instalados…",
  empty: "Nenhum programa encontrado no registo do Windows.",
  noMatches: "Nenhum programa corresponde à pesquisa.",
  searchLabel: "Pesquisar por nome, editora ou versão",
  searchPlaceholder: "Pesquisar…",
  notAvailable: "não disponível",
  tableCaption: "Programas instalados neste computador",
  columns: {
    name: "Nome",
    publisher: "Editora",
    version: "Versão",
    installDate: "Data de instalação",
    actions: "Ações",
  },
  summary: (total: number) =>
    `${total} ${total === 1 ? "programa instalado" : "programas instalados"}`,
  filteredSummary: (shown: number, total: number) =>
    `${shown} de ${total} programas correspondem à pesquisa`,
};

export const SCAN_ERROR_MESSAGES: Record<ScanErrorCode, string> = {
  invalidPath: "Caminho inválido.",
  notFound: "Caminho não encontrado.",
  notADirectory: "O caminho não é uma pasta.",
  accessDenied: "Sem permissão para ler esta pasta.",
  io: "Não foi possível ler o caminho.",
};

// Etapa 4: Desinstalação e resíduos (FR-02/03/04)

export const UNINSTALL_STATUS_MESSAGES: Record<UninstallStatus, string> = {
  success: "Desinstalação concluída com sucesso.",
  failed: "A desinstalação falhou.",
  noUninstallString:
    "Este programa não tem desinstalador oficial registado.",
};

export const UNINSTALL_FAILURE_MESSAGES: Record<
  UninstallFailure,
  (exitCode: number | null) => string
> = {
  invalidCommand: () => "Comando de desinstalação inválido.",
  spawnFailed: () => "Não foi possível iniciar o desinstalador oficial.",
  nonZeroExit: (code) =>
    `O desinstalador terminou com o código ${code ?? "?"}.`,
  terminatedWithoutCode: () =>
    "O desinstalador terminou sem código de saída.",
  timeout: () => "Tempo esgotado à espera do desinstalador.",
};

export const RESIDUAL_TYPE_LABELS: Record<ResidualType, string> = {
  programFilesFolder: "Pasta em Program Files",
  programFiles86Folder: "Pasta em Program Files (x86)",
  localAppDataFolder: "Pasta em AppData\\Local",
  roamingAppDataFolder: "Pasta em AppData\\Roaming",
  registryUninstallKey: "Chave de desinstalação",
};

export const UNINSTALL_MESSAGES = {
  uninstallButton: "Desinstalar",
  confirmUninstallButton: "Confirmar desinstalação",
  cancelButton: "Cancelar",
  closePanelButton: "Fechar",
  uninstalling: "A executar o desinstalador oficial…",
  findResidualsButton: "Procurar resíduos",
  detectingResiduals: "A detetar resíduos…",
  noResiduals: "Nenhum resíduo detetado.",
  residualsFor: (name: string) => `Resíduos de «${name}»`,
  previewTotal: (count: number, size: string) =>
    `Pré-visualização: ${count} ${count === 1 ? "item" : "itens"} · ${size} a libertar`,
  deleteSelectedButton: "Apagar selecionados",
  confirmTitle: "Confirmar remoção",
  confirmBody: (count: number, size: string) =>
    `Vai apagar ${count} ${count === 1 ? "item" : "itens"} (${size}). Tens a certeza?`,
  confirmDeleteButton: "Confirmar e apagar",
  deleting: "A apagar…",
  reportTitle: "Relatório da remoção",
  reportSummary: (deleted: number, failed: number) =>
    `${deleted} ${deleted === 1 ? "item apagado" : "itens apagados"} · ${failed} ${failed === 1 ? "falha" : "falhas"}`,
};

// Etapa 5: Limpeza do Sistema + diálogo de confirmação transversal (FR-05/06/07)

export const SYSTEM_CLEAN_CATEGORY_LABELS: Record<CleanCategoryId, string> = {
  userTemp: "Temporários do utilizador",
  systemTemp: "Temporários do Windows",
  windowsUpdateTemp: "Windows Update",
  browserCache: "Cache do navegador",
  recycleBin: "Reciclagem",
};

export const SYSTEM_CLEAN_CATEGORY_HINTS: Record<CleanCategoryId, string> = {
  userTemp: "Ficheiros temporários da sessão do utilizador.",
  systemTemp: "Ficheiros temporários do Windows (C:\\Windows\\Temp).",
  windowsUpdateTemp: "Downloads já aplicados do Windows Update.",
  browserCache: "Cache e Code Cache do Chrome, Edge, Brave e Firefox.",
  recycleBin: "Conteúdo da Reciclagem da unidade do sistema.",
};

export const SYSTEM_CLEAN_MESSAGES = {
  analyzeButton: "Analisar",
  reanalyzeButton: "Analisar novamente",
  analyzing: "A analisar as categorias…",
  intro:
    "Analisa temporários e caches do sistema. Nada é apagado sem confirmação prévia.",
  emptyStateTitle: "Nada a recuperar",
  emptyStateBody:
    "A análise não encontrou ficheiros temporários nem caches para limpar. O sistema está limpo.",
  notAnalyzedTitle: "Ainda não analisado",
  notAnalyzedBody:
    "Analisa as categorias para veres quanto espaço podes recuperar. Nada é apagado sem a tua confirmação.",
  filesSummary: (files: number, size: string) =>
    `${files.toLocaleString("pt-PT")} ${files === 1 ? "ficheiro" : "ficheiros"} · ${size}`,
  locationsLabel: "Localizações",
  selectAll: "Selecionar todos",
  selectCategory: (category: string) => `Selecionar todos em ${category}`,
  protectedItem: "Caminho protegido",
  protectedBadge: "Protegido",
  contextTitle: "Limpeza do Sistema",
  categoryError: "Não foi possível analisar esta categoria.",
  previewButton: "Pré-visualizar e confirmar…",
  selectionSummary: (count: number, size: string) =>
    `${count} ${count === 1 ? "item selecionado" : "itens selecionados"} · ${size}`,
  loadError: "Não foi possível analisar. Tenta novamente.",
};

// Etapa 6: Vertente developer — caches de build (FR-08/09/10)

export const DEV_ARTIFACT_TYPE_LABELS: Record<DevArtifactType, string> = {
  rustTarget: "Compilação Rust (target)",
  cargoArchives: "Pacotes comprimidos do Cargo",
  cargoSources: "Código extraído das dependências Cargo",
  pipCache: "Cache pip",
  pythonBytecode: "Bytecode Python (__pycache__)",
  gradleCache: "Caches de compilação Gradle",
  nugetCache: "Cache HTTP do NuGet",
  nextCache: "Cache de compilação Next.js",
  nodeModules: "node_modules",
  npmCache: "Cache npm",
  pnpmStore: "Armazém pnpm",
  yarnCache: "Cache Yarn",
  dockerImage: "Imagem Docker órfã (dangling)",
  dockerVolume: "Volume Docker não utilizado",
};

export const DEV_NOT_REMOVABLE_MESSAGES: Record<DevNotRemovableReason, string> = {
  unverifiedTarget: "A pasta target não foi identificada como uma compilação do Cargo. Apenas para consulta.",
  manualConfirmation:
    "Volume Docker: apagar pode perder dados — exige confirmação manual.",
  protected: "Caminho protegido do Windows — nunca é apagado.",
};

export const DOCKER_UNAVAILABLE_MESSAGES: Record<DockerUnavailableReason, string> = {
  notInstalled: "Docker não está instalado ou não está no PATH.",
  daemonUnavailable: "O daemon do Docker não está a responder.",
  commandFailed: "A Docker CLI devolveu um erro.",
  timeout: "A Docker CLI não respondeu a tempo.",
};

export const DEVELOPER_MESSAGES = {
  chooseFoldersButton: "Escolher pastas…",
  addMoreButton: "Adicionar pastas…",
  analyzeButton: "Analisar",
  reanalyzeButton: "Analisar novamente",
  analyzing: "A analisar as pastas escolhidas…",
  intro:
    "Só as pastas que escolhes são varridas — nunca o disco inteiro. Nada é apagado sem confirmação.",
  noRootsTitle: "Ainda sem pastas escolhidas",
  noRootsBody:
    "Escolhe as pastas que queres analisar. A app só varre essas pastas — nunca o disco inteiro por defeito.",
  rootsLabel: "Pastas raiz escolhidas",
  removeRoot: (path: string) => `Remover a pasta ${path} da lista`,
  emptyRootTitle: "Nada detetado nesta pasta",
  emptyRootBody:
    "Nenhum artefacto de build (target, node_modules, caches npm/pnpm/yarn) foi encontrado nesta pasta.",
  rootError: "Não foi possível analisar esta pasta.",
  accessDenied: "Sem permissão para ler esta pasta.",
  summary: (count: number, size: string) =>
    `${count} ${count === 1 ? "artefacto" : "artefactos"} · ${size}`,
  dockerTitle: "Docker",
  dockerUnavailable: "Docker indisponível —",
  dockerImagesTitle: "Imagens órfãs (dangling)",
  dockerVolumesTitle: "Volumes não utilizados",
  dockerVolumesNote:
    "Os volumes não são apagados automaticamente: apagar um volume pode perder dados e exige confirmação manual.",
  dockerNone: "Nada por limpar.",
  selectAll: "Selecionar todos",
  selectType: (type: string) => `Selecionar todos os artefactos do tipo ${type}`,
  cleanButton: "Limpar selecionados…",
  selectionSummary: (count: number, size: string) =>
    `${count} ${count === 1 ? "item selecionado" : "itens selecionados"} · ${size}`,
  loadError: "Não foi possível analisar. Tenta novamente.",
};

// Etapa 7: Dashboard e relatório (FR-15)

/** Rótulo da categoria «Resíduos de desinstalação» — cartão do dashboard,
 * origem da operação de remoção de resíduos. */
export const RESIDUALS_CATEGORY_LABEL = "Resíduos de desinstalação";

export const DASHBOARD_MESSAGES = {
  intro:
    "As tuas análises mais recentes, somadas por categoria. Nada é apagado sem a tua confirmação.",
  inviteTitle: "Ainda sem análises",
  inviteBody:
    "Analisa as categorias para veres quanto espaço podes recuperar. Nada é apagado sem a tua confirmação.",
  totalLabel: "Espaço recuperável",
  totalHint:
    "Só o que a app consegue limpar: exclui caminhos protegidos e itens que exigem confirmação manual.",
  nothingTitle: "Nada por limpar de momento",
  nothingBody:
    "As análises não encontraram espaço recuperável — o sistema está limpo.",
  nothingWithOperation: (size: string) =>
    `A tua última operação já libertou ${size}.`,
  lastOperation: (
    date: string,
    source: string,
    size: string,
    deleted: number,
    failed: number,
  ) =>
    `Última operação: ${date} · ${source} · ${size} libertados · ${deleted} ${
      deleted === 1 ? "item apagado" : "itens apagados"
    } · ${failed} ${failed === 1 ? "falha" : "falhas"}`,
  noOperations: "Ainda sem operações de limpeza.",
  viewReport: "Ver relatório",
  systemTitle: "Limpeza do Sistema",
  systemHint: "Temporários e caches do sistema.",
  developerTitle: "Limpeza Developer",
  developerHint: "Caches de build nas pastas que escolhes.",
  residualsTitle: RESIDUALS_CATEGORY_LABEL,
  residualsHint: "Resíduos de programas já desinstalados.",
  analyzeButton: "Analisar",
  reanalyzeButton: "Analisar novamente",
  analyzingSystem: "A analisar as categorias…",
  analyzingDeveloper: "A analisar as pastas escolhidas…",
  notAnalyzed: "Ainda não analisado.",
  analyzeError: "Não foi possível analisar. Tenta novamente.",
  noRootsYet: "Ainda sem pastas escolhidas.",
  chooseFolders: "Escolher pastas…",
  noResidualDetection:
    "Ainda sem detecção de resíduos. A deteção corre por programa, em Programas Instalados.",
  findResiduals: "Procurar resíduos",
  residualFor: (name: string) => `Programa: ${name}`,
  analyzedAt: (when: string) => `Analisado às ${when}`,
  detectedAt: (when: string) => `Detetado às ${when}`,
  itemsSummary: (count: number, size: string) =>
    `${count} ${count === 1 ? "item" : "itens"} · ${size}`,
  nothingInCategory: "Nada recuperável nesta categoria.",
};

export const REPORT_MESSAGES = {
  emptyTitle: "Ainda sem operações de limpeza",
  emptyBody:
    "Depois de uma limpeza ou desinstalação, podes consultar os resultados aqui.",
  title: "Relatório da operação",
  freed: (size: string) => `Espaço libertado: ${size}`,
  summary: (deleted: number, failed: number) =>
    `${deleted} ${deleted === 1 ? "item apagado" : "itens apagados"} · ${failed} ${
      failed === 1 ? "falha" : "falhas"
    }`,
  byCategory: "Detalhe por categoria",
  categoryColumns: {
    category: "Categoria",
    deleted: "Apagados",
    failed: "Falhas",
    freed: "Espaço libertado",
  },
  failuresTitle: "Falhas",
  failuresNone: "Sem falhas — todos os itens confirmados foram apagados.",
  exportButton: "Exportar CSV…",
  exportDialogTitle: "Exportar relatório",
  exporting: "A exportar…",
  exported: (path: string) => `Relatório exportado para ${path}.`,
  exportErrorInvalidPath: "Caminho de exportação inválido.",
  exportErrorIo: "Não foi possível escrever o ficheiro.",
};

export const DELETE_DIALOG_MESSAGES = {
  defaultTitle: "Confirmar eliminação",
  summary: (count: number, size: string) =>
    `${count} ${count === 1 ? "item" : "itens"} · ${size} a libertar`,
  nonDeletableTitle: "Não apagáveis",
  protectedReason: "Caminho protegido do Windows — nunca é apagado.",
  cancelButton: "Cancelar",
  confirmButton: (count: number) => `Apagar ${count} ${count === 1 ? "item" : "itens"}`,
  deleting: "A apagar…",
  progressLabel: (done: number, total: number) => `A apagar item ${done} de ${total}`,
  reportTitle: "Relatório da operação",
  reportFreed: (size: string) => `Espaço libertado: ${size}`,
  reportSummary: (deleted: number, failed: number) =>
    `${deleted} ${deleted === 1 ? "item apagado" : "itens apagados"} · ${failed} ${failed === 1 ? "não apagado" : "não apagados"}`,
  reportFailedTitle: "Itens não apagáveis",
  reportByCategory: "Por categoria",
  reportOtherCategory: "Outros",
  closeButton: "Fechar",
};
