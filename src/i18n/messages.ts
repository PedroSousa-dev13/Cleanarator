import type {
  CleanCategoryId,
  DeleteReason,
  DeleteStatus,
  DevArtifactType,
  DevNotRemovableReason,
  DockerUnavailableReason,
  InventoryErrorCode,
  ScanErrorCode,
  UninstallStatus,
  UninstallFailure,
  ResidualType,
  SnapshotEntryKind,
  AnchorGroup,
  CacheImpact,
  VhdxKind,
  CompactStatus,
  CompactStep,
  ScanBackend,
  FileTypeCategory,
  AppRuleRisk,
} from "../api";

// PT-PT por chave (proposta da arquitetura, secção 5). Os códigos vêm do Rust
// e são mapeados aqui — nada de texto do sistema em inglês na interface.
export const DELETE_STATUS_MESSAGES: Record<DeleteStatus, string> = {
  deleted: "Item apagado.",
  recycled: "Movido para a Reciclagem.",
  simulated: "Simulado — nada foi alterado.",
  protected: "Caminho protegido do Windows — nunca é apagado.",
  permissionDenied: "Sem permissão para apagar. Verifica as permissões da pasta.",
  inUse: "Ficheiro em uso. Fecha a aplicação que o está a usar e tenta novamente.",
  notFound: "Já não existe.",
  failed: "Não foi possível apagar.",
};

/** Mapeamento dos códigos tipados `DeleteReason` vindos do Rust (M0.1/M0.2).
 * Nunca usar texto PT-PT vindo do backend: o núcleo devolve apenas o código. */
export const DELETE_REASON_MESSAGES: Record<DeleteReason, string> = {
  recycleFallbackNetworkVolume:
    "Unidade de rede ou caminho de rede sem Reciclagem — eliminado permanentemente (fallback por item).",
  recycleFallbackUnavailable:
    "Não foi possível usar a Reciclagem — eliminado permanentemente por fallback explícito.",
  recycleFallbackShellPermanent:
    "O Windows removeu o item sem o colocar na Reciclagem.",
  recycleBinItem: "Já estava na Reciclagem — eliminado permanentemente ao esvaziar.",
  recycleWouldDelete: "O Windows não indicou que ia usar a Reciclagem. A operação foi cancelada e o original foi mantido.",
  recycleUnavailable: "O Windows não conseguiu reciclar o item. Fecha as aplicações que o estejam a usar e tenta novamente.",
  recycleNetwork: "A Reciclagem não está disponível nesta unidade de rede. O item foi mantido.",
  duplicateTarget: "Caminho repetido. Só foi processada a primeira ocorrência.",
  requiresPermanent: "Este item já está na Reciclagem. Para o remover, escolhe Permanente e confirma.",
  recycleAborted:
    "Envio para a Reciclagem cancelado — o item foi mantido (não foi forçado apagamento permanente).",
  registryBackupSaved:
    "Chave de registo removida com cópia .reg guardada (o registo não usa a Reciclagem).",
  registryBackupFailed:
    "Não foi possível guardar a cópia do registo. A chave foi mantida.",
  dockerPermanent: "Imagem Docker removida permanentemente pela CLI do Docker.",
  elevationUacDeclined:
    "Elevação recusada no aviso do UAC — este item não foi alterado.",
  elevationTimedOut:
    "Tempo esgotado à espera da execução como administrador — o estado deste item não foi confirmado.",
  elevationLaunchFailed:
    "Não foi possível iniciar a execução como administrador — este item não foi alterado.",
  elevationWorkerFailed:
    "A tarefa de administrador terminou sem resultado válido — analisa novamente antes de repetir.",
  excludedByUser: "Excluído nas definições — nunca é removido.",
  ancestorOfInstalledProgram:
    "Pasta partilhada por outro programa instalado — nunca é apagada (guarda de ascendência).",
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
  searchPlaceholderFull: "Pesquisar programas…",
  refreshTitle: "Atualizar programas",
  refreshButton: "Atualizar",
  findResidualsButton: "Procurar resíduos",
  uninstallButton: "Desinstalar",
  noUninstaller: "Este programa não tem desinstalador oficial registado.",
  registryLoadError: "Não foi possível ler o registo. Atualiza a lista.",
  sortColumns: {
    name: "Nome",
    publisher: "Editora",
    version: "Versão",
    sizeBytes: "Tamanho est.",
    installDate: "Instalação",
  },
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
  selectProgram: (name: string) => `Selecionar ${name} para desinstalação em lote`,
  selectAllVisible: "Selecionar todos os programas visíveis",
  selectedCount: (count: number) =>
    `${count} ${count === 1 ? "selecionado" : "selecionados"}`,
  batchUninstallButton: (count: number) =>
    `Desinstalar selecionados (${count})`,
  batchTitle: (count: number) =>
    `Desinstalação em lote · ${count} ${count === 1 ? "programa" : "programas"}`,
  batchRunning: (done: number, total: number, name: string) =>
    `A desinstalar ${done + 1} de ${total}: ${name}`,
  batchReportTitle: "Relatório da desinstalação em lote",
  batchConfirmed: "Desinstalação confirmada.",
  batchFailed: (reason: string) => `Não desinstalado — ${reason}`,
  batchNoUninstaller:
    "Sem desinstalador oficial registado — não desinstalado (podes tentar a limpeza forçada individual).",
  batchSource: (count: number) =>
    `Desinstalação em lote (${count} ${count === 1 ? "programa" : "programas"})`,
  batchClose: "Fechar relatório",
  batchCancelBlocked: "Aguarda o fim da fila de desinstalação.",
  tracedButton: "Rastrear instalação…",
  tracedFilterName: "Instaladores",
  tracedRunning: "A rastrear a instalação… conclui o instalador na janela dele.",
  tracedDone: (name: string, count: number) =>
    `Instalação rastreada: «${name}» (${count} ${count === 1 ? "entrada" : "entradas"}). A próxima desinstalação usa este perfil.`,
  tracedErrors: {
    invalidPath: "Escolhe um instalador válido (.exe, .msi, .bat ou .cmd).",
    spawnFailed: "Não foi possível iniciar o instalador escolhido.",
    nonZeroExit: "O instalador terminou com erro — perfil não guardado.",
    timeout: "Tempo esgotado à espera do instalador — perfil não guardado.",
    io: "Não foi possível guardar o perfil de instalação rastreada.",
  } as Record<string, string>,
  dismissNotice: "Fechar aviso",
};

export const SCAN_ERROR_MESSAGES: Record<ScanErrorCode, string> = {
  invalidPath: "Caminho inválido.",
  notFound: "Caminho não encontrado.",
  notADirectory: "O caminho não é uma pasta.",
  accessDenied: "Sem permissão para ler esta pasta.",
  io: "Não foi possível ler o caminho.",
  cancelled: "Análise interrompida.",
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
  installLocationFolder: "Pasta de instalação",
  publisherFolder: "Pasta do fabricante",
  localAppDataProgramsFolder: "Pasta em AppData\\Local\\Programs",
  programDataFolder: "Pasta em ProgramData",
  localLowFolder: "Pasta em AppData\\LocalLow",
  commonFilesFolder: "Pasta em Common Files",
  startMenuShortcut: "Atalho no Menu Iniciar",
  desktopShortcut: "Atalho no Ambiente de Trabalho",
  registryUninstallKey: "Chave de desinstalação",
};

export const UNINSTALL_MESSAGES = {
  uninstallButton: "Desinstalar",
  confirmUninstallButton: "Confirmar desinstalação",
  cancelButton: "Cancelar",
  closeButton: "Fechar",
  closePanelButton: "Fechar",
  uninstalling: "A executar o desinstalador oficial…",
  findingResiduals: "A procurar resíduos…",
  demoUninstallNote: "Demonstração: a desinstalação será simulada.",
  realUninstallNote:
    "O Cleanarator vai executar o desinstalador oficial e procurar resíduos após a remoção.",
  silentUninstallWarning:
    "A desinstalação é silenciosa e não pede nova confirmação.",
  officialUnavailable: "O desinstalador não está disponível.",
  registryUnconfirmed:
    "Não foi possível confirmar a remoção no registo. Verifica o programa antes de continuar.",
  uninstallStartError: "Não foi possível iniciar ou verificar a desinstalação.",
  officialCategory: "Desinstalador oficial",
  residualsScanError: "Não foi possível procurar resíduos.",
  installedPreviewNote:
    "Programa instalado. Os itens associados são apenas para consulta.",
  uninstalledNote:
    "Desinstalação concluída. Confirma que os resíduos não contêm dados importantes.",
  reviewButton: "Rever seleção",
  adminBadgeNote: "Requer administrador",
  uninstallSource: (name: string) => `Desinstalação de ${name}`,
  residualsContextTitle: (name: string) => `Resíduos de ${name}`,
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
  // M1/M2: identidade, fotografia/comparação, limpeza forçada e rastreada.
  forcedConfirmButton: "Tirar fotografia e continuar",
  forcedConfirmNote:
    "Este programa não tem desinstalador oficial. Vamos tirar uma fotografia ao sistema, pedir-te para fechar o programa e comparar com uma segunda fotografia para propor resíduos. A remoção confirma apenas «resíduos limpos», não uma desinstalação oficial.",
  snapshotBefore: "A tirar a primeira fotografia do sistema…",
  snapshotAfter: "A tirar a segunda fotografia e a comparar…",
  snapshotFailed: "Não foi possível tirar a fotografia do sistema.",
  snapshotExpired:
    "A fotografia inicial já não está disponível. Fecha e repete a operação.",
  runningAppsTitle: "Executáveis em execução",
  runningAppsNote:
    "Estes executáveis estão a correr dentro da pasta de instalação. Fecha-os antes de continuar — o Cleanarator nunca fecha processos por ti.",
  runningAppsRecheck: "Voltar a verificar",
  runningAppsContinue: "Continuar mesmo assim",
  forcedConfirmationTitle: "Confirmar limpeza forçada",
  forcedConfirmationBody:
    "Sem desinstalador oficial, o resultado será «resíduos limpos», não «desinstalação confirmada». Vamos tirar a segunda fotografia e propor os itens criados durante a operação.",
  forcedConfirmationButton: "Tirar segunda fotografia",
  forcedResultsNote:
    "Sem desinstalador oficial: revê os resíduos detetados pela comparação. A remoção confirma apenas resíduos limpos — não é uma desinstalação confirmada.",
  snapshotGroupProbably: "Provavelmente desta aplicação",
  snapshotGroupRelated: "Relacionado — verifica antes de apagar",
  snapshotManualBadge: "Remoção manual (administrador)",
  snapshotFilteredNote: (count: number) =>
    `${count} ${count === 1 ? "entrada ignorada" : "entradas ignoradas"} pelos filtros (ruído, tempo ou sem ligação ao programa).`,
  snapshotSourceTraced: "Candidatos obtidos de um perfil de instalação rastreada.",
  snapshotSourceSnapshot:
    "Candidatos obtidos pela comparação de fotografias antes/depois.",
  snapshotAdminBadge: "Requer administrador",
  consultOnlyNote: "Só para consulta enquanto o programa está instalado.",
  residualsSectionTitle: "Resíduos detetados",
};

export const SNAPSHOT_KIND_LABELS: Record<SnapshotEntryKind, string> = {
  registryKey: "Chave de registo",
  registryValue: "Valor de registo",
  folder: "Pasta",
  shortcut: "Atalho",
};

export const SNAPSHOT_GROUP_LABELS: Record<AnchorGroup, string> = {
  probably: UNINSTALL_MESSAGES.snapshotGroupProbably,
  related: UNINSTALL_MESSAGES.snapshotGroupRelated,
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
  systemTemp:
    "Ficheiros temporários do Windows (C:\\Windows\\Temp) — exigem administrador.",
  windowsUpdateTemp:
    "Downloads já aplicados do Windows Update — exigem administrador.",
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
  filesCount: (files: number) =>
    `${files.toLocaleString("pt-PT")} ${files === 1 ? "ficheiro" : "ficheiros"}`,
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
  adminBadge: "Requer administrador",
  adminCategoryHint:
    "Podes selecionar estes itens: a remoção pede uma única elevação UAC para todo o lote.",
  irreversibleBadge: "Irreversível",
  noItems: "Sem itens disponíveis.",
  protectedCountNote: (count: number) => `${count} itens protegidos pelo Windows`,
  incompleteScanNotice:
    "A análise ficou incompleta. Podes rever os resultados das localizações analisadas.",
  windowsStorageTitle: "Armazenamento do Windows",
  windowsStorageBody:
    "Podes também gerir temporários do Windows e atualizações nas definições de armazenamento do Windows. O Windows Update pode manter ficheiros em uso, que são reportados com motivo.",
  windowsStorageDemoPath:
    "Definições → Sistema → Armazenamento → Ficheiros temporários",
  windowsStorageOpenButton: "Abrir Armazenamento do Windows ↗",
  excludedBadge: "Excluído",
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
  pythonToolCache: "Caches de pytest, mypy e Ruff",
  angularCache: "Cache de compilação Angular",
  turboCache: "Cache de tarefas do Turborepo",
  parcelCache: "Cache de compilação Parcel",
  dotnetObj: "Ficheiros intermédios do .NET (obj)",
  gradleBuild: "Resultados de compilação Gradle",
  cypressCache: "Binários do Cypress",
  electronCache: "Cache de transferências do Electron",
  npxCache: "Pacotes temporários do npx",
  nodeModules: "node_modules",
  npmCache: "Cache npm",
  pnpmStore: "Armazém pnpm",
  yarnCache: "Cache Yarn",
  dockerImage: "Imagem Docker órfã (dangling)",
  dockerVolume: "Volume Docker não utilizado",
  goBuildCache: "Cache de compilação Go",
  goModCache: "Módulos Go (GOMODCACHE)",
  composerCache: "Cache Composer",
  mavenRepository: "Repositório Maven (~/.m2)",
  condaPackages: "Pacotes conda",
  huggingFaceCache: "Modelos Hugging Face",
  ollamaModels: "Modelos Ollama",
  nugetPackages: "Pacotes NuGet",
  playwrightBrowsers: "Browsers Playwright",
  puppeteerCache: "Cache Puppeteer",
  unityLibrary: "Library do Unity",
  bunCache: "Cache Bun",
  denoCache: "Cache Deno",
  uvCache: "Cache uv",
  poetryCache: "Cache Poetry",
  vsCodeCachedData: "Cache do VS Code (CachedData / Code Cache)",
  vcpkgCache: "Cache binário vcpkg",
  conanCache: "Cache Conan",
  cmakeCache: "Cache CMake",
  nodeGypCache: "Cache node-gyp",
  dockerBuildxCache: "Cache local Docker buildx",
  androidBuildCache: "Cache de build Android",
  dockerBuildCache: "Build cache Docker",
};

export const DEV_NOT_REMOVABLE_MESSAGES: Record<DevNotRemovableReason, string> = {
  excluded: "Excluído nas definições — nunca é removido.",
  unverifiedTarget: "A pasta target não foi identificada como uma compilação do Cargo. Apenas para consulta.",
  manualConfirmation:
    "Remoção manual: apagar pode perder dados — exige confirmação manual.",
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
    "Não foram encontrados ficheiros de compilação ou caches reconhecidas nesta pasta.",
  rootError: "Não foi possível analisar esta pasta.",
  accessDenied: "Sem permissão para ler esta pasta.",
  summary: (count: number, size: string) =>
    `${count} ${count === 1 ? "artefacto" : "artefactos"} · ${size}`,
  dockerTitle: "Docker",
  dockerUnavailable: "Docker indisponível —",
  dockerSummaryTitle: "Espaço por categoria (docker system df)",
  dockerSummarySize: "Ocupado",
  dockerSummaryReclaimable: "Recuperável",
  dockerSummaryLabels: {
    images: "Imagens",
    containers: "Contentores",
    localVolumes: "Volumes locais",
    buildCache: "Build cache",
  },
  dockerImagesTitle: "Imagens órfãs (dangling)",
  dockerBuildCacheTitle: "Build cache (buildx)",
  dockerBuildCacheNote:
    "Apaga apenas as entradas de build cache selecionadas e confirmadas, pelo respetivo id.",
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
  analyzePrefix: (target: string) => `Analisar ${target}`,
  modeLabels: {
    tools: "Caches globais",
    projects: "Projetos",
    docker: "Docker",
    wsl: "WSL / Docker",
  } as const,
  analyzingShort: "A analisar…",
  measuringTitle: "A medir o espaço ocupado…",
  projectsTitle: "Pastas de trabalho",
  dockerEngineTitle: "Motor Docker local",
  toolsTitle: "Pastas conhecidas do teu perfil",
  projectsIntro:
    "Procura dependências, caches e ficheiros de compilação de projetos Node.js, Python, Rust, .NET, Gradle e Unity nas pastas escolhidas, até oito níveis.",
  dockerIntro:
    "A análise consulta a linha de comandos do Docker. Não precisas de escolher uma pasta.",
  toolsIntro:
    "A análise mede apenas as caches conhecidas, sem percorrer todo o disco. Não inclui as ferramentas instaladas pelo Cargo nem as credenciais.",
  locationsSummaryLabel: "Ver localizações de análise",
  cargoLocationsText:
    "CARGO_HOME (por defeito %USERPROFILE%\\.cargo) → registry\\cache e registry\\src",
  localAppDataLocationsText:
    "%LOCALAPPDATA% → npm-cache\\_cacache, pnpm\\store, Yarn\\Cache, pip\\Cache e NuGet\\v3-cache",
  gradleLocationText: "%USERPROFILE% → .gradle\\caches",
  folderPickerError: "Não foi possível abrir o seletor de pastas.",
  rootsAriaLabel: "Pastas escolhidas",
  noneFoundAccessible:
    "Não foram encontrados artefactos nas localizações acessíveis.",
  reviewSelectionButton: "Rever seleção",
  reviewContextTitle: (label: string) => `Developer · ${label}`,
  spaceByLabel: (projects: boolean) =>
    `Espaço por ${projects ? "projeto" : "ferramenta"}`,
  estimatedNote:
    "Tamanhos estimados. Fecha as ferramentas antes de limpar. Poderá ser necessário voltar a descarregar dependências ou recompilar.",
  impactLabels: {
    safe: "Reconstruível",
    redownload: "Requer novo download",
    manualOnly: "Remoção manual",
  } as Record<CacheImpact, string>,
  requiresCloseNote: "Fecha a ferramenta antes de limpar.",
  adminBadge: "Requer administrador",
  ageToday: "alterado hoje",
  ageDays: (days: number) =>
    `há ${days} ${days === 1 ? "dia" : "dias"}`,
  ageMonths: (months: number) =>
    `há ${months} ${months === 1 ? "mês" : "meses"}`,
  ageYears: (years: number) =>
    `há ${years} ${years === 1 ? "ano" : "anos"}`,
  toolsLocationsExtraText:
    "Também mede Go, Composer, Maven, conda, NuGet (pacotes), Playwright, Puppeteer, Bun, Deno, uv, Poetry, VS Code (CachedData / Cache), vcpkg, Conan, CMake, node-gyp, Docker buildx, Android build-cache, Hugging Face e Ollama (estes dois últimos só para consulta).",
  suggestionsTitle: "Sugestões de pastas de projetos",
  suggestionsIntro:
    "Pastas detetadas no teu perfil. Nunca são adicionadas automaticamente — usa «Adicionar» apenas nas que quiseres analisar.",
  addSuggestionButton: "Adicionar",
};

// M3.1 — WSL2 e Docker Desktop (compactar vhdx, nunca apagar)

export const VHDX_MESSAGES = {
  title: "Discos virtuais WSL e Docker Desktop",
  intro:
    "Os ficheiros .vhdx guardam dados de distribuições WSL e do Docker Desktop. O Cleanarator nunca os apaga: só os compacta para recuperar espaço livre interno, com `fstrim` na distro (quando identificada) e confirmação + administrador. Em WSL 2.4+ podes também ativar ficheiros esparsos sem UAC.",
  analyzeButton: "Procurar discos virtuais",
  analyzing: "A procurar discos virtuais…",
  noneFound:
    "Não foram encontrados discos virtuais WSL ou Docker Desktop neste perfil.",
  sizeLabel: (size: string) => `${size} ocupados`,
  shutdownWarning:
    "Aviso: `wsl --shutdown` para TODAS as distribuições WSL em execução, não apenas a selecionada. Guarda o trabalho antes de continuar.",
  kindLabels: {
    wsl: "WSL",
    dockerDesktop: "Docker Desktop",
  } as Record<VhdxKind, string>,
  stateLabels: {
    running: "Em execução",
    stopped: "Parada",
    installing: "A instalar",
    uninstalling: "A desinstalar",
    converting: "A converter",
  },
  sparseButton: "Ativar esparso (sem UAC)",
  sparseDone: "Ficheiro esparso ativado para esta distribuição.",
  sparseFailed: "Não foi possível ativar o ficheiro esparso.",
  stepLabels: {
    wslFstrim: "fstrim na distro",
    wslShutdown: "wsl --shutdown",
    diskpartCompact: "diskpart (compact vdisk)",
    optimizeVhd: "Optimize-VHD -Mode Full",
    wslSetSparse: "wsl --manage --set-sparse true",
  } as Record<CompactStep, string>,
  compactButton: "Compactar…",
  confirmTitle: (label: string) => `Compactar «${label}»`,
  confirmBody: (path: string) =>
    `Vai ser pedido administrador (UAC). Passos: fstrim na distro (quando identificada), wsl --shutdown (para todas as distros WSL), e Optimize-VHD -Mode Full (se o Hyper-V existe) ou diskpart (attach readonly → compact vdisk → detach), seguido de --set-sparse true quando suportado. O ficheiro ${path} nunca é apagado — só compactado.`,
  confirmAdminNote: "Requer administrador (um aviso UAC).",
  demoNotice: "Demonstração: a compactação é simulada; nenhum ficheiro real é alterado.",
  confirmButton: "Compactar (pedir administrador)",
  cancelButton: "Cancelar",
  closeButton: "Fechar",
  running: "A compactar… aprova o aviso do administrador.",
  done: (before: string, after: string, saved: string) =>
    `Compactado: ${before} → ${after} (recuperados ${saved}).`,
  failed: "A compactação não foi concluída — o disco ficou como estava.",
  statusLabels: {
    completed: "Concluído",
    uacDeclined: "Elevação recusada no UAC.",
    timedOut: "Tempo esgotado à espera da compactação.",
    launchFailed: "Não foi possível iniciar a compactação como administrador.",
    workerFailed: "A compactação terminou com erro.",
    invalidDisk: "Disco virtual inválido ou já não existe.",
  } as Record<CompactStatus, string>,
  loadError: "Não foi possível procurar discos virtuais.",
};

// M5.1 — Limpeza por aplicação (regras declarativas no Rust; do backend só
// vêm códigos tipados e nomes de marca — todo o resto é PT-PT aqui)

export const APP_RULE_RISK_LABELS: Record<AppRuleRisk, string> = {
  cache: "Cache",
  review: "Revise antes de apagar",
};

export const APP_CLEANUP_MESSAGES = {
  analyzeButton: "Analisar aplicações",
  reanalyzeButton: "Analisar novamente",
  analyzing: "A analisar as pastas conhecidas das aplicações…",
  loadError: "Não foi possível analisar. Tenta novamente.",
  notAnalyzedTitle: "Ainda não analisado",
  notAnalyzedBody:
    "Analisa as caches das aplicações conhecidas para veres quanto espaço podes recuperar. Nada é apagado sem a tua confirmação.",
  emptyStateTitle: "Nada detetado",
  emptyStateBody:
    "Nenhuma das pastas de cache conhecidas das aplicações existe neste perfil — nada por limpar.",
  contextTitle: "Limpeza por aplicação",
  previewButton: "Pré-visualizar e confirmar…",
  selectionSummary: (count: number, size: string) =>
    `${count} ${count === 1 ? "item selecionado" : "itens selecionados"} · ${size}`,
  itemsCount: (count: number) =>
    `${count} ${count === 1 ? "pasta" : "pastas"}`,
  selectAppAria: (name: string) => `Selecionar todas as pastas de ${name}`,
  requiresCloseBadge: "Fecha a app",
  runningAppsTitle: "Executáveis em execução",
  runningAppsNote:
    "Estas aplicações estão a correr e podem bloquear os ficheiros. Fecha-as antes de limpar — o Cleanarator nunca fecha processos por ti.",
  recheckRunningButton: "Voltar a verificar",
  unknownAppError: "Aplicação desconhecida.",
  ageToday: "alterado hoje",
  ageDays: (days: number) => `há ${days} ${days === 1 ? "dia" : "dias"}`,
  ageMonths: (months: number) =>
    `há ${months} ${months === 1 ? "mês" : "meses"}`,
  ageYears: (years: number) => `há ${years} ${years === 1 ? "ano" : "anos"}`,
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
  eyebrow: "Espaço recuperável",
  filesInCategories: (files: string, count: number, partial: boolean) =>
    `${files} ficheiros em ${count} categorias${partial ? " · análise parcial" : ""}`,
  analysisFailed: "A análise falhou. Tenta novamente.",
  idleSummary: "Análise de temporários e caches do sistema",
  reviewCleanup: "Rever limpeza",
  analyzeNew: "Analisar novamente",
  analyzeSystem: "Analisar sistema",
  toolsTitle: "Ferramentas",
  lastAnalysisAt: (time: string) => `Última análise: ${time}`,
  programsManage: "Gerir programas",
  programsCount: (count: number) => `${count} programas instalados`,
  viewCategories: "Ver categorias",
  tempAndCaches: "Temporários e caches",
  toRecover: (size: string) => `${size} a recuperar`,
  exploreDisk: "Explorar disco",
  analyzingShort: "A analisar…",
  freeSpace: (size: string) => `${size} livres`,
  exploreFolders: "Explorar pastas",
  exploreDiskAction: "Explorar disco",
  cachesAndBuilds: "Caches e compilações",
  analyzeCaches: "Analisar caches",
  storageTitle: "Armazenamento",
  usedLabel: "utilizado",
  driveLabel: (root: string) => `Disco local (${root})`,
  usedWord: "Utilizado",
  freeWord: "Livre",
  totalWord: "Total",
  capacityUnavailable: "Capacidade indisponível.",
  recentActivityTitle: "Atividade recente",
  viewAll: "Ver tudo",
  noSessionOperations: "Ainda não há operações nesta sessão.",
  withFailures: "Com falhas",
  completedShort: "Concluída",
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
    recycled: "Na Reciclagem",
    simulated: "Simulados",
    failed: "Falhas",
    freed: "Espaço libertado",
  },
  detailsColumns: {
    category: "Categoria",
    item: "Item",
    status: "Estado",
    freed: "Libertado",
  },
  operationLabel: "Operação",
  uninstallDone: "Desinstalação concluída",
  uninstallNotConfirmed: "Desinstalação não confirmada",
  uninstallNoFailures: "Sem falhas.",
  recycled: (size: string) =>
    `Movido para a Reciclagem: ${size} (o espaço só é libertado ao esvaziar)`,
  simulated: (size: string) => `Simulado: ${size} — nada foi apagado nem alterado`,
  simulatedSummary: (count: number) =>
    `${count} ${count === 1 ? "item simulado" : "itens simulados"}`,
  outcomeSummary: (deleted: number, recycled: number, simulated: number, failed: number) => {
    const parts = [
      `${deleted} ${deleted === 1 ? "item apagado" : "itens apagados"}`,
    ];
    if (recycled > 0)
      parts.push(
        `${recycled} ${recycled === 1 ? "movido para a Reciclagem" : "movidos para a Reciclagem"}`,
      );
    if (simulated > 0)
      parts.push(
        `${simulated} ${simulated === 1 ? "simulado" : "simulados"}`,
      );
    parts.push(`${failed} ${failed === 1 ? "falha" : "falhas"}`);
    return parts.join(" · ");
  },
  storageError:
    "Não foi possível atualizar o histórico guardado. Verifica o espaço disponível.",
  exportCsvHeaders: ["Categoria", "Caminho", "Estado", "Bytes libertados", "Motivo"] as const,
  exportFilename: "relatorio-cleanarator.csv",
  failuresTitle: "Falhas",
  failuresNone: "Sem falhas — todos os itens confirmados foram concluídos.",
  exportButton: "Exportar CSV…",
  exportDialogTitle: "Exportar relatório",
  exporting: "A exportar…",
  exported: (path: string) => `Relatório exportado para ${path}.`,
  exportErrorInvalidPath: "Caminho de exportação inválido.",
  exportErrorIo: "Não foi possível escrever o ficheiro.",
};

export const RESTORE_POINT_MESSAGES = {
  title: "Ponto de restauro",
  optInLabel: "Criar ponto de restauro antes de operações grandes",
  optInHelp:
    "Quando ativo, o Cleanarator tenta criar um ponto de restauro do Windows antes de desinstalações em lote e de limpezas grandes (acima do limiar). Requer administrador e a Proteção do Sistema ativa.",
  protectionEnabled: "Proteção do Sistema: ativa.",
  protectionDisabled:
    "Proteção do Sistema: desativada. O Windows não irá criar pontos de restauro até ativares a proteção.",
  protectionUnknown:
    "Proteção do Sistema: não foi possível confirmar. O Cleanarator só saberá ao tentar criar o ponto.",
  adminNote: "Criar um ponto de restauro pede administrador (um único pedido UAC).",
  thresholds: (items: number, gb: number) =>
    `Considera-se operação grande: mais de ${items} itens ou mais de ${gb} GB selecionados.`,
  willCreate:
    "Será criado um ponto de restauro antes desta operação (pode pedir administrador).",
  skippedSimulate: "Modo Simular: não é criado ponto de restauro.",
  status: {
    created: "Ponto de restauro criado.",
    protectionDisabled:
      "Ponto de restauro não criado: a Proteção do Sistema está desativada.",
    adminRequired: "Ponto de restauro não criado: é necessário administrador.",
    skipped: "Ponto de restauro não foi criado (opção desligada).",
    uacDeclined: "Ponto de restauro não criado: o pedido de administrador foi recusado.",
    timedOut: "Ponto de restauro não criado: tempo esgotado.",
    launchFailed: "Ponto de restauro não criado: não foi possível iniciar o processo elevado.",
    workerFailed: "Ponto de restauro não criado: falha no processo elevado.",
    checkpointFailed:
      "Ponto de restauro não criado: o Windows recusou a criação (verifica a Proteção do Sistema).",
  },
};

export const DELETE_DIALOG_MESSAGES = {
  defaultTitle: "Confirmar eliminação",
  summary: (count: number, size: string) =>
    `${count} ${count === 1 ? "item" : "itens"} · ${size}`,
  simulateSummarySuffix: "a simular (nada será alterado)",
  recycleSummarySuffix: "a mover para a Reciclagem",
  permanentSummarySuffix: "a eliminar permanentemente",
  nonDeletableTitle: "Não apagáveis",
  protectedReason: "Caminho protegido do Windows — nunca é apagado.",
  excludedReason: "Excluído nas definições — nunca é removido.",
  cancelButton: "Cancelar",
  confirmButton: (count: number) => `Apagar ${count} ${count === 1 ? "item" : "itens"}`,
  simulateButton: (count: number) => `Simular ${count} ${count === 1 ? "item" : "itens"}`,
  recycleButton: (count: number) =>
    `Mover ${count} ${count === 1 ? "item" : "itens"} para a Reciclagem`,
  deleting: "A executar a operação…",
  progressLabel: (done: number, total: number) => `Item ${done} de ${total}`,
  reportTitle: "Relatório da operação",
  reportFreed: (size: string) => `Espaço libertado: ${size}`,
  reportSummary: (deleted: number, failed: number) =>
    `${deleted} ${deleted === 1 ? "item apagado" : "itens apagados"} · ${failed} ${failed === 1 ? "não apagado" : "não apagados"}`,
  reportFailedTitle: "Itens não concluídos",
  reportByCategory: "Por categoria",
  reportOtherCategory: "Outros",
  closeButton: "Fechar",
  demoNotice: "Demonstração: nenhum ficheiro real será alterado.",
  registryBackupNote:
    "Antes de remover cada chave de registo, guardamos uma cópia .reg em %LOCALAPPDATA%\\Cleanarator\\Registo. Sem cópia, a chave não é removida. As chaves não vão para a Reciclagem.",
  registryRecycleNote:
    "As chaves de registo não vão para a Reciclagem: são removidas permanentemente, sempre com cópia .reg (apenas validadas em modo Simular).",
  adminBadge: "Requer administrador",
  adminNote: (count: number) =>
    `${count} ${count === 1 ? "item exige" : "itens exigem"} administrador. Serão executados num único lote com um só aviso do UAC.`,
  simulateNote: "Simulação (dry run): valida a blocklist, lê e mede tudo sem apagar nem escrever nada em disco — nem no registo.",
  binModeNotice: "A seleção inclui itens que já estão na Reciclagem. Desmarca-os ou escolhe Simular ou Permanente. O modo escolhido aplica-se a toda a seleção.",
  recycleNotice:
    "O espaço só é libertado quando esvaziares a Reciclagem. Se o Windows recusar a operação, o Cleanarator não tenta eliminar o ficheiro de forma permanente.",
  permanentConfirmLabel:
    "Confirmo que quero eliminar estes itens de forma permanente (sem passar pela Reciclagem).",
  modeLabel: "Modo de remoção",
  modes: {
    recycle: "Reciclagem",
    simulate: "Simular",
    permanent: "Permanente",
  },
  recycledBytesLabel: (size: string) => `Movido para a Reciclagem: ${size}`,
  recycledSpaceNote:
    "Reciclado não é espaço libertado: o disco só recupera este espaço quando esvaziares a Reciclagem.",
  simulatedBytesLabel: (size: string) => `Total medido na simulação: ${size}`,
  simulatedSpaceNote: "Simulação concluída: nenhum ficheiro, pasta ou chave foi alterado.",
  reportSummaryMixed: (deleted: number, recycled: number, simulated: number, failed: number) => {
    const parts = [
      `${deleted} ${deleted === 1 ? "item apagado" : "itens apagados"}`,
    ];
    if (recycled > 0)
      parts.push(`${recycled} ${recycled === 1 ? "reciclado" : "reciclados"}`);
    if (simulated > 0)
      parts.push(`${simulated} ${simulated === 1 ? "simulado" : "simulados"}`);
    parts.push(`${failed} ${failed === 1 ? "não concluído" : "não concluídos"}`);
    return parts.join(" · ");
  },
  itemReasonsTitle: "Motivos e destino dos itens",
  fallbackBadge: "Destino/motivo",
  uacDeclinedBanner:
    "A elevação do UAC foi recusada: nenhum dos itens de administrador foi alterado.",
  restorePointDescription: (context: string) => 'Cleanarator: antes de ' + context,
  restorePointTitle: 'Ponto de restauro',
};

export const SCHEDULE_MESSAGES = {
  title: "Limpeza agendada",
  intro:
    "Executa uma limpeza segura automaticamente no Programador de Tarefas do Windows. Só corre quando ativas esta opção e só remove categorias seguras (sem administrador). Nada é apagado sem este opt-in explícito.",
  enabledLabel: "Ativar limpeza agendada",
  enabledHint:
    "Quando ativa, o Cleanarator cria/atualiza a tarefa \"CleanaratorAutoCleanup\" para o utilizador atual (sem elevação). Quando desativa, a tarefa é removida.",
  frequencyLabel: "Frequência",
  frequencyDaily: "Diária",
  frequencyWeekly: "Semanal",
  weekdayLabel: "Dia da semana",
  weekdays: {
    mon: "Segunda-feira",
    tue: "Terça-feira",
    wed: "Quarta-feira",
    thu: "Quinta-feira",
    fri: "Sexta-feira",
    sat: "Sábado",
    sun: "Domingo",
  } as Record<string, string>,
  timeLabel: "Hora (24h)",
  timeHint: "Formato HH:MM (ex.: 09:00).",
  categoriesLabel: "Categorias a limpar",
  categoryLabels: {
    userTemp: "Temporários do utilizador",
    browserCache: "Caches de navegadores",
    recycleBin: "Reciclagem",
  } as Record<string, string>,
  categoryHint:
    "Apenas categorias seguras. Temporários do Windows e atualizações do Windows exigem administrador e não estão disponíveis na limpeza agendada.",
  modeLabel: "Modo de remoção",
  binModeError: "Para esvaziar a Reciclagem é preciso escolher Permanente. Essa opção aplica-se a todas as categorias selecionadas.",
  modeRecycle: "Reciclagem (recomendado)",
  modePermanent: "Permanente",
  modeHint:
    "O modo selecionado aplica-se a todas as categorias, em cada execução. A eliminação permanente é irreversível.",
  saveButton: "Guardar agendamento",
  saving: "A guardar…",
  saved: "Agendamento guardado.",
  removed: "Agendamento desativado e tarefa removida.",
  saveError: "Não foi possível guardar o agendamento.",
  saveBeforeRun: "Guarda as alterações antes de executar a limpeza.",
  confirmPermanentSchedule: "Cada execução vai apagar definitivamente os itens das categorias escolhidas. Queres ativar esta limpeza?",
  confirmPermanentRun: "Queres apagar agora e de forma definitiva os itens das categorias guardadas?",
  runNowButton: "Executar agora",
  runningNow: "A executar limpeza agendada…",
  runNowDone: "Execução concluída. Veja o relatório abaixo.",
  runNowError: "Não foi possível concluir a execução agendada.",
  statusTitle: "Estado",
  taskRegistered: "Tarefa registada no Programador de Tarefas.",
  taskNotRegistered: "Nenhuma tarefa registada.",
  nextRunLabel: "Próxima execução",
  nextRunUnknown: "não disponível",
  lastReportTitle: "Último relatório",
  noLastReport: "Ainda não há relatórios de limpeza agendada.",
  reportPath: (path: string) => `Ficheiro: ${path}`,
  reportAt: (when: string) => `Data: ${when}`,
  reportItems: (count: number) => `Itens analisados: ${count}`,
  reportFreed: (size: string) => `Espaço libertado: ${size}`,
  reportMoved: (size: string) => `Movido para a Reciclagem: ${size}`,
  reportFailures: (count: number) => `Falhas: ${count}`,
  reportDeleted: (count: number) => `Apagados: ${count}`,
  reportRecycled: (count: number) => `Reciclados: ${count}`,
  reportProtected: (count: number) => `Protegidos/excluídos: ${count}`,
  failuresTitle: "Itens com falha ou protegidos",
  noFailures: "Sem falhas.",
  categoryErrorsTitle: "Erros ao analisar categorias",
  neverDeletesWithoutOptIn:
    "O Cleanarator nunca apaga nada sem confirmação. A limpeza agendada só corre porque a ativou explicitamente.",
  statusLabels: {
    completed: "Concluída",
    timedOut: "Tempo esgotado (o processo não foi terminado; o estado pode ser desconhecido)",
    launchFailed: "Não foi possível iniciar o processo",
    workerFailed: "O processo terminou sem relatório válido",
    invalidProfile: "O perfil guardado mudou ou é inválido. Revê o agendamento antes de executar.",
  } as Record<string, string>,
  errorCodes: {
    io: "Erro de leitura/escrita ao guardar definições ou relatórios.",
    schtasksFailed: "O Programador de Tarefas do Windows devolveu um erro.",
    invalidProfile: "O perfil de agendamento é inválido.",
    exeNotFound: "Não foi possível localizar o executável do Cleanarator para registar a tarefa.",
  } as Record<string, string>,
};

export const LIST_MESSAGES = {
  previous: "Anterior",
  next: "Seguinte",
  range: (first: number, last: number, count: number) =>
    first.toLocaleString("pt-PT") + "–" + last.toLocaleString("pt-PT") + " de " + count.toLocaleString("pt-PT"),
};

export const DISK_MESSAGES = {
  analyzeDiskButton: (drive: string) => `Analisar disco ${drive}`,
  chooseFolderButton: "Escolher pasta",
  scannedAt: (time: string) => `Análise de ${time}`,
  opening: "A abrir pasta…",
  refresh: "Atualizar análise",
  snapshotError: "Esta pasta já não está no mapa. Abre uma pasta anterior ou atualiza a análise.",
  reviewCleanupButton: "Rever limpeza",
  cancelButton: "Cancelar",
  analyzingPath: (path: string) => `A analisar ${path}`,
  idleIntro:
    "Escolhe o disco do sistema ou uma pasta para criar o mapa de utilização. Marca as pastas ou ficheiros que queres limpar — nada é apagado sem confirmação.",
  cleanSelectionSummary: (count: number, size: string) =>
    `${count} ${count === 1 ? "item selecionado" : "itens selecionados"} · ${size}`,
  cleanSelectedButton: (count: number) =>
    `Limpar selecionados (${count})…`,
  cleanContextTitle: (path: string) => `Limpeza em ${path}`,
  selectItem: (path: string) => `Selecionar ${path} para limpeza`,
  selectVisible: "Selecionar todos os itens visíveis para limpeza",
  skippedSummary: (skipped: number, omitted: number) =>
    `${skipped} entradas inacessíveis ou ligações ignoradas · ${omitted} itens menores omitidos da lista.`,
  filesCountSuffix: "ficheiros",
  noVisibleItems: "Sem itens visíveis nesta pasta.",
  showInExplorerButton: "Mostrar no Explorador",
  scanError: "Não foi possível analisar esta pasta. Verifica as permissões.",
  cancelError: "Não foi possível interromper a análise.",
  openFolderError: "Não foi possível abrir o seletor de pastas.",
  explorerOpenError: "Não foi possível abrir o Explorador.",
  // M4.1/M4.3 — backend, cache e tipos de ficheiro
  backendLabels: {
    walk: "Varrimento por pastas",
    mft: "Varrimento MFT (NTFS, administrador)",
    cached: "Mapa em memória",
  } as Record<ScanBackend, string>,
  cacheNote: (hits: number, misses: number) =>
    hits > 0
      ? `Cache incremental: ${hits} ${hits === 1 ? "pasta reutilizada" : "pastas reutilizadas"}, ${misses} ${misses === 1 ? "rescandida" : "rescandidas"}.`
      : `Cache incremental: ${misses} ${misses === 1 ? "pasta analisada" : "pastas analisadas"}.`,
  typesTitle: "Tipos de ficheiro",
  typesIntro: "Agregação por extensão a partir do mesmo varrimento, sem varrer duas vezes.",
  typesEmpty: "Sem ficheiros classificados nesta análise.",
  typeLabels: {
    video: "Vídeo",
    image: "Imagens",
    iso: "ISOs e discos virtuais",
    archive: "Arquivos",
    memoryDump: "Dumps de memória",
    audio: "Áudio",
    document: "Documentos",
    code: "Código",
    executable: "Executáveis e sistema",
    other: "Outros",
  } as Record<FileTypeCategory, string>,
  typeFilesLabel: (count: number) =>
    `${count} ${count === 1 ? "ficheiro" : "ficheiros"}`,
  // M4.2 — comparar varrimentos
  compareTitle: "Comparar varrimentos",
  compareIntro:
    "Compara dois resumos guardados do mesmo volume ou pasta para ver o que cresceu.",
  compareEmpty:
    "Ainda não há varrimentos guardados. Analisa um disco ou pasta primeiro.",
  compareNeedTwo: "São precisos pelo menos dois varrimentos guardados.",
  compareSelectFrom: "Varrimento anterior",
  compareSelectTo: "Varrimento recente",
  compareButton: "Comparar",
  compareLoading: "A carregar varrimentos guardados…",
  compareError: "Não foi possível comparar estes varrimentos.",
  scanOptionLabel: (root: string, date: string, size: string) =>
    `${root} · ${date} · ${size}`,
  compareTotal: (delta: string) => `Variação total: ${delta}`,
  compareFilesDelta: (delta: number) =>
    `${delta > 0 ? "+" : delta < 0 ? "-" : ""}${Math.abs(delta).toLocaleString("pt-PT")} ${Math.abs(delta) === 1 ? "ficheiro" : "ficheiros"}`,
  compareFoldersTitle: "Pastas que mudaram",
  compareFilesTitle: "Ficheiros que cresceram",
  compareNoChanges: "Sem diferenças entre os dois varrimentos.",
  compareColumns: {
    item: "Pasta ou ficheiro",
    from: "Antes",
    to: "Agora",
    delta: "Variação",
  },
};

export const TOOLFINDER_MESSAGES = {
  buttonLabel: "Pesquisar ferramentas",
  dialogLabel: "Mapa de ferramentas",
  searchLabel: "Pesquisar menus e funções",
  searchPlaceholder: "Pesquisar menus e funções…",
  noResults: "Sem resultados. Experimenta «Cargo» ou «temporários».",
  shortcutClose: "Fechar",
  aliases: {
    installed: "atualizar programas aplicações remover desinstalar resíduos registo",
    projects: "build builds rust cargo node.js next.js python",
    tools: "registry cache pacotes dependências go composer maven conda ollama huggingface wsl vhdx compactar",
    map: "escolher pasta disco uso espaço cancelar análise tipos ficheiro comparar scans mft cache",
    report: "exportar relatório csv recuperar registo",
  },
};

export const SIDEBAR_MESSAGES = {
  closeMenu: "Fechar menu",
  navAriaLabel: "Navegação principal",
  demoMode: "Modo de demonstração",
  localApp: "Aplicação local",
};

export const APP_MESSAGES = {
  menuLabel: "Menu",
  darkTheme: "Tema escuro",
  lightTheme: "Tema claro",
  helpLabel: "Ajuda",
  helpTitle: "Ajuda",
  closeLabel: "Fechar",
  demoTag: "Demo",
  demoHelp:
    "Modo de demonstração: dados fictícios. Nenhuma ação afeta o teu PC. Para usar dados reais, abre a aplicação para Windows.",
  shortcutHelpBefore: "Usa ",
  shortcutHelpAfter:
    " para pesquisar todos os menus e funções. As opções sob o título mudam a vista da ferramenta.",
  helpUninstallTitle: "Desinstalador",
  helpUninstallBody:
    " — seleciona um programa e segue o assistente oficial. Confirma que o programa foi removido antes de apagar resíduos.",
  helpCleanupTitle: "Limpeza",
  helpCleanupBody:
    " — fecha as aplicações, revê as categorias e escolhe o modo de remoção: Reciclagem (predefinição), Simular ou Permanente (exige confirmação extra).",
  helpDiskTitle: "Análise de disco",
  helpDiskBody:
    " — escolhe uma unidade ou pasta e abre os blocos do mapa para explorar o espaço ocupado. Marca pastas ou ficheiros para os limpar com confirmação (Reciclagem por predefinição); clicar no bloco abre a pasta.",
  helpDeveloperTitle: "Developer",
  helpDeveloperBody:
    " — compara caches globais, projetos e imagens Docker. Exporta os relatórios no Histórico antes de fechar a aplicação.",
  settingsLightTheme: "Tema claro",
  settingsAutomaticScan: "Analisar temporários e caches ao iniciar",
  settingsRememberHistory: "Guardar o histórico neste dispositivo",
  settingsConfirmClearHistory:
    "Apagar o histórico guardado? Os resultados atuais continuam disponíveis até fechares a aplicação.",
  settingsDemoHistoryNote: "O histórico da demonstração é fictício e não fica guardado.",
  settingsHistoryPrivacyNote:
    "Por predefinição, o histórico só dura uma sessão. Se ativares esta opção, os últimos 20 relatórios, incluindo caminhos, podem ficar guardados localmente. Desativa-a para apagar os relatórios guardados.",
  settingsRegistryNote:
    "As cópias das chaves de registo são independentes do histórico. Encontram-se em %LOCALAPPDATA%\\Cleanarator\\Registo.",
  settingsDefaultDeleteMode: "Modo de remoção por predefinição",
  settingsDefaultDeleteModeHint:
    "Podes mudar de modo sempre que abrires a janela de confirmação: Reciclagem é a predefinição segura.",
};

export const SETTINGS_MESSAGES = {
  warningCorrupted:
    "O ficheiro de definições estava corrompido. Guardámos uma cópia .bak e repusemos os valores predefinidos.",
  warningUnknownSchema:
    "O ficheiro de definições tem uma versão de esquema mais recente ou desconhecida. Guardámos uma cópia .bak e usámos os valores predefinidos.",
  dismissWarning: "Fechar aviso",
  saveError: "Não foi possível guardar as definições. Verifica as permissões e o espaço em disco.",
  exclusionsTitle: "Exclusões de limpeza e resíduos",
  exclusionsIntro:
    "Caminhos ou chaves de registo nesta lista nunca são apagados pelo Cleanarator, mesmo que cheguem à lista confirmada. A proteção é aplicada no Rust, antes de qualquer remoção — não apenas nesta janela.",
  exclusionsAddLabel: "Caminho absoluto ou chave de registo a excluir",
  exclusionsPlaceholder: "C:\\Pasta\\Protegida ou HKCU\\Software\\Aplicação",
  exclusionsAddButton: "Adicionar exclusão",
  exclusionsRemoveLabel: (path: string) => `Remover exclusão ${path}`,
  exclusionsRemoveButton: "Remover",
  exclusionsEmpty:
    "Ainda não há exclusões. A proteção base do Windows e os caminhos que já escolhes não são afetados.",
  exclusionsInvalid:
    "Indica um caminho absoluto válido (ex.: C:\\Pasta) ou uma subchave HKCU\\... / HKLM\\... — não uses caminhos relativos nem uma hive inteira.",
  exclusionsDuplicate: "Este caminho ou chave já está na lista de exclusões.",
  exclusionsEffectNote:
    "Depois de guardares, os itens cobertos aparecem nas análises como não selecionáveis com o motivo «Excluído». Podes remover uma exclusão aqui a qualquer momento.",
  settingsFileNote:
    "As definições ficam guardadas em %APPDATA%\\Cleanarator\\settings.json.",
  restorePointSectionTitle: RESTORE_POINT_MESSAGES.title,
  restorePointSectionHelp: RESTORE_POINT_MESSAGES.optInHelp,
  restorePointToggle: RESTORE_POINT_MESSAGES.optInLabel,
  restorePointProtection: "Proteção do Sistema",
  restorePointProtectionEnabled: RESTORE_POINT_MESSAGES.protectionEnabled,
  restorePointProtectionDisabled: RESTORE_POINT_MESSAGES.protectionDisabled,
  restorePointProtectionUnknown: RESTORE_POINT_MESSAGES.protectionUnknown,
  restorePointProtectionDisabledHelp:
    "Ativa a Proteção do Sistema nas Definições de Sistema do Windows para permitir a criação de pontos de restauro.",
  restorePointAdminNote: RESTORE_POINT_MESSAGES.adminNote,
  restorePointThresholds: RESTORE_POINT_MESSAGES.thresholds,
};

export const DIAGNOSTICS_MESSAGES = {
  title: "Diagnóstico para suporte",
  description:
    "Exporta um ZIP com os registos de operações (contagens e motivos, sem caminhos pessoais nos logs nem cópias do registo), a versão do Cleanarator e a build do Windows. Útil para identificar a causa de uma falha.",
  logsNote:
    "Os logs ficam em %LOCALAPPDATA%\\Cleanarator\\logs e são rodados a cada 30 dias. No modo Simular não é escrito nenhum log.",
  exportButton: "Exportar diagnóstico…",
  exporting: "A exportar diagnóstico…",
  exported: (path: string) => `Diagnóstico exportado para ${path}.`,
  demoExported:
    "Demonstração: aqui seria guardado um ficheiro ZIP de diagnóstico com logs e versão/build.",
  exportError:
    "Não foi possível exportar o diagnóstico. Escolhe uma pasta válida com permissão de escrita.",
  dialogTitle: "Guardar diagnóstico",
  defaultFilename: "cleanarator-diagnostico.zip",
};
