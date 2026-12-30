import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import * as demo from "./demo";
export const isDemo = !isTauri();
export interface Capacity {
  root: string;
  totalBytes: number;
  freeBytes: number;
}
export type ScanBackend = "walk" | "mft" | "cached";

export type FileTypeCategory =
  | "video"
  | "image"
  | "iso"
  | "archive"
  | "memoryDump"
  | "audio"
  | "document"
  | "code"
  | "executable"
  | "other";

export interface TypeUsage {
  category: FileTypeCategory;
  bytes: number;
  fileCount: number;
}

export interface DiskReport {
  items: ScannedItem[];
  largest: ScannedItem[];
  totalBytes: number;
  fileCount: number;
  skipped: number;
  omitted: number;
  /** M4.1b: backend usado no varrimento (walk ou MFT NTFS). */
  backend: ScanBackend;
  /** M4.1a: pastas de topo reutilizadas da cache incremental. */
  cacheHits: number;
  cacheMisses: number;
  /** M4.3: agregação por tipo de ficheiro. */
  byType: TypeUsage[];
}
export const diskCapacity = async (): Promise<Capacity> =>
  isDemo ? demo.capacity() : invoke("disk_capacity");
export const analyzeDisk = async (
  path: string,
  scanId: number,
): Promise<DiskReport> =>
  isDemo ? demo.disk(path) : invoke("analyze_disk", { path, scanId, indexed: true });
export const openDiskFolder = async (path: string, scanId: number): Promise<DiskReport> =>
  isDemo ? demo.disk(path, true) : invoke("open_disk_folder", { path, scanId });
export const cancelDiskScan = async (scanId: number) => {
  if (!isDemo) await invoke("cancel_disk_scan", { scanId });
};

export type ItemKind = "file" | "directory";

export interface ScannedItem {
  path: string;
  kind: ItemKind;
  sizeBytes: number;
  /** Preenchido pelo Rust: bloqueado pela blocklist (não selecionável). */
  protected?: boolean;
  /** Preenchido pelo Rust: excluído nas definições (não selecionável). */
  excluded?: boolean;
}

export type ScanErrorCode =
  | "invalidPath"
  | "notFound"
  | "notADirectory"
  | "accessDenied"
  | "io"
  | "cancelled";

export interface ScanError {
  code: ScanErrorCode;
}

export interface InstalledProgram {
  name: string;
  sizeBytes: number | null;
  publisher: string | null;
  version: string | null;
  /** ISO `YYYY-MM-DD`, quando o registo a tiver. */
  installDate: string | null;
  uninstallString: string | null;
  /** Desinstalação silenciosa, quando o registo a tiver. */
  quietUninstallString: string | null;
  /** M1.1: pasta de instalação normalizada (`InstallLocation`), quando válida. */
  installLocation: string | null;
  /** M1.1: caminho do ícone normalizado (`DisplayIcon` sem `,0`). */
  displayIcon: string | null;
}

export type InventoryErrorCode = "accessDenied" | "io";

export interface InventoryError {
  code: InventoryErrorCode;
}

/** Modo de remoção (M0.2): Reciclagem por predefinição, permanente com
 * confirmação extra, ou simulação sem qualquer escrita. */
export type DeleteMode = "recycle" | "permanent" | "simulate";

export type DeleteStatus =
  | "deleted"
  | "recycled"
  | "simulated"
  | "protected"
  | "permissionDenied"
  | "inUse"
  | "notFound"
  | "failed";

/** Códigos tipados de motivo vindos do Rust — o texto PT-PT vive em messages.ts. */
export type DeleteReason =
  | "recycleFallbackNetworkVolume"
  | "recycleFallbackUnavailable"
  | "recycleFallbackShellPermanent"
  | "recycleBinItem"
  | "recycleAborted"
  | "recycleUnavailable"
  | "recycleWouldDelete"
  | "recycleNetwork"
  | "requiresPermanent"
  | "duplicateTarget"
  | "registryBackupSaved"
  | "registryBackupFailed"
  | "dockerPermanent"
  | "elevationUacDeclined"
  | "elevationTimedOut"
  | "elevationLaunchFailed"
  | "elevationWorkerFailed"
  | "excludedByUser"
  | "ancestorOfInstalledProgram";

export interface DeleteItemResult {
  path: string;
  /** Bytes efetivamente libertados (0 para reciclado, simulado ou falha). */
  freedBytes: number;
  /** Bytes medidos do item antes da operação. */
  sizeBytes: number;
  status: DeleteStatus;
  /** Código de motivo tipado (fallback de Reciclagem, UAC, cópia .reg, etc.). */
  reason?: DeleteReason | null;
  /** Caminho extra (ex.: localização do `.reg`) ou stderr técnico da CLI Docker. */
  detail?: string | null;
}

export type ActionId =
  | "userTemp"
  | "systemTemp"
  | "windowsUpdateTemp"
  | "browserCache"
  | "recycleBin"
  | "developerCache"
  | "programFilesResidual"
  | "registryHkcuResidual"
  | "registryHklmResidual";

export interface ActionCapability {
  action: ActionId;
  requiresAdmin: boolean;
}

export type ElevationStatus =
  | "completed"
  | "uacDeclined"
  | "timedOut"
  | "launchFailed"
  | "workerFailed"
  | "invalidJob";

// M6.1 — Ponto de restauro (opt-in, antes de operações grandes)
export type ProtectionState = "enabled" | "disabled" | "unknown";
export type RestorePointFailure =
  | "uacDeclined"
  | "timedOut"
  | "launchFailed"
  | "workerFailed"
  | "checkpointFailed";

export type RestorePointStatus =
  | "created"
  | "protectionDisabled"
  | "adminRequired"
  | "skipped"
  | { failed: RestorePointFailure };

export interface RestorePointStatusReport {
  protection: ProtectionState;
  featureEnabled: boolean;
  requiresAdmin: boolean;
  minItems: number;
  minBytes: number;
  sessionIntervalMinutes: number | null;
}

export interface RestorePointRequest {
  description: string;
}

export interface ElevatedRunResult {
  status: ElevationStatus;
  results: DeleteItemResult[];
  /** M6.1: desfecho tipado do ponto de restauro (só quando pedido). */
  restorePoint?: RestorePointStatus | null;
}

export interface DeleteProgressEvent {
  done: number;
  total: number;
  path: string;
}

// Etapa 4: Desinstalação e resíduos (FR-02/03/04)

export type UninstallStatus = "success" | "failed" | "noUninstallString";

export type UninstallFailure =
  | "invalidCommand"
  | "spawnFailed"
  | "nonZeroExit"
  | "terminatedWithoutCode"
  | "timeout";

export interface UninstallResult {
  status: UninstallStatus;
  /** Código de saída do desinstalador, quando este chegou a terminar. */
  exitCode: number | null;
  /** Motivo da falha (código — o texto PT-PT vive nos messages). */
  failure: UninstallFailure | null;
}

export type ResidualType =
  | "programFilesFolder"
  | "programFiles86Folder"
  | "localAppDataFolder"
  | "roamingAppDataFolder"
  | "installLocationFolder"
  | "publisherFolder"
  | "localAppDataProgramsFolder"
  | "programDataFolder"
  | "localLowFolder"
  | "commonFilesFolder"
  | "startMenuShortcut"
  | "desktopShortcut"
  | "registryUninstallKey";

/** M2.1: alvo de registo tipado — chave ou valor (`Run`/`RunOnce`). */
export type RegistryTarget =
  | { kind: "key"; path: string }
  | { kind: "value"; key: string; name: string };

/** Caminho de apresentação de um alvo de registo (chave ou `CHAVE\Valor`). */
export function registryTargetPath(target: RegistryTarget): string {
  return target.kind === "key" ? target.path : `${target.key}\\${target.name}`;
}

export interface Residual {
  path: string;
  residualType: ResidualType;
  /** Bytes ocupados; 0 para entradas de registo. */
  sizeBytes: number;
  /** M0.1: true para Program Files/ProgramData e chaves HKLM. */
  requiresAdmin: boolean;
  /** M1.1: false = só consulta (pasta InstallLocation enquanto instalado). */
  removable: boolean;
  /** M2.1: alvo tipado quando é uma entrada de registo. */
  registry?: RegistryTarget | null;
}

export function listInstalledPrograms(): Promise<InstalledProgram[]> {
  if (isDemo) return demo.inventory();
  return invoke<InstalledProgram[]>("list_installed_programs");
}

export function scanItems(path: string): Promise<ScannedItem[]> {
  return invoke<ScannedItem[]>("scan_items", { path });
}

export function deleteItems(
  paths: string[],
  mode: DeleteMode,
): Promise<DeleteItemResult[]> {
  if (isDemo) return demo.remove(paths, mode);
  return invoke<DeleteItemResult[]>("delete_items", { paths, mode });
}

/** Tabela de capacidades por ação (M0.1): permite marcar "Requer administrador". */
export function getActionCapabilities(): Promise<ActionCapability[]> {
  if (isDemo) return demo.actionCapabilities();
  return invoke<ActionCapability[]>("get_action_capabilities");
}

/** Executa um lote elevado (um único UAC) agrupando ficheiros e alvos de registo. */
export function runElevatedDelete(
  paths: string[],
  registryTargets: RegistryTarget[],
  mode: DeleteMode,
  restorePoint?: { description: string } | null,
): Promise<ElevatedRunResult> {
  if (isDemo) return demo.elevatedDelete(paths, registryTargets, mode, restorePoint);
  return invoke<ElevatedRunResult>("run_elevated_delete", {
    paths,
    registryTargets,
    mode,
    restorePoint: restorePoint ?? null,
  });
}

export function onDeleteProgress(
  handler: (event: DeleteProgressEvent) => void,
): Promise<UnlistenFn> {
  if (isDemo) return Promise.resolve(() => {});
  return listen<DeleteProgressEvent>("delete:progress", (event) =>
    handler(event.payload),
  );
}

// Etapa 5: Temporários/caches do sistema (FR-05/06/07)

export type CleanCategoryId =
  | "userTemp"
  | "systemTemp"
  | "windowsUpdateTemp"
  | "browserCache"
  | "recycleBin";

export interface CleanItem {
  path: string;
  kind: ItemKind;
  sizeBytes: number;
  /** true quando a blocklist recusa apagar (caminho protegido). */
  protected: boolean;
  /** M0.1: true quando a remoção real exige administrador (UAC). */
  requiresAdmin: boolean;
  /** M0.3: true quando o utilizador excluiu este caminho nas definições. */
  excluded?: boolean;
}

export interface CategoryReport {
  id: CleanCategoryId;
  /** true quando a categoria exige administrador (ex.: Temp do Windows). */
  requiresAdmin: boolean;
  /** Pastas efetivamente analisadas. */
  locations: string[];
  items: CleanItem[];
  /** Nº total de ficheiros (recursivo) nas localizações legíveis. */
  fileCount: number;
  totalBytes: number;
  /** Motivo de inacessibilidade (ex.: sem permissão); null quando lida. */
  error: ScanError | null;
}

/** Mede as cinco categorias (só leitura). Nunca apaga nada. */
export function analyzeSystemClean(): Promise<CategoryReport[]> {
  if (isDemo) return demo.system();
  return invoke<CategoryReport[]>("analyze_system_clean");
}

/** Executa o desinstalador oficial e aguarda o fim (FR-02). */
export function uninstallProgram(
  uninstallString: string,
): Promise<UninstallResult> {
  if (isDemo) return demo.uninstall(uninstallString);
  return invoke<UninstallResult>("uninstall_program", { uninstallString });
}

/** Deteta resíduos típicos de um programa (FR-03; M1.1/M1.2). Só leitura.
 * `installed = true` marca a pasta `InstallLocation` como só consulta. */
export function detectResiduals(
  programName: string,
  publisher: string | null,
  installLocation: string | null,
  installed: boolean,
): Promise<Residual[]> {
  if (isDemo) return demo.residuals(programName, publisher, installLocation, installed);
  return invoke<Residual[]>("detect_residuals", {
    programName,
    publisher,
    installLocation,
    installed,
  });
}

/** Remove apenas os alvos de registo confirmados (FR-04 + M0.2 + M2.1).
 * Chaves nunca vão para a Reciclagem (sempre com cópia `.reg`); em `simulate`
 * só valida e devolve `Simulated` sem exportar nem apagar. */
export function deleteRegistryResiduals(
  targets: RegistryTarget[],
  mode: DeleteMode,
): Promise<DeleteItemResult[]> {
  if (isDemo) return demo.removeRegistry(targets, mode);
  return invoke<DeleteItemResult[]>("delete_registry_residuals", { targets, mode });
}

// Etapa 6: Vertente developer — caches de build (FR-08/09/10)

export type DevArtifactType =
  | "rustTarget"
  | "cargoArchives"
  | "cargoSources"
  | "gradleCache"
  | "nugetCache"
  | "pipCache"
  | "pythonBytecode"
  | "nextCache"
  | "pythonToolCache"
  | "angularCache"
  | "turboCache"
  | "parcelCache"
  | "dotnetObj"
  | "gradleBuild"
  | "cypressCache"
  | "electronCache"
  | "npxCache"
  | "nodeModules"
  | "npmCache"
  | "pnpmStore"
  | "yarnCache"
  | "dockerImage"
  | "dockerVolume"
  | "goBuildCache"
  | "goModCache"
  | "composerCache"
  | "mavenRepository"
  | "condaPackages"
  | "huggingFaceCache"
  | "ollamaModels"
  | "nugetPackages"
  | "playwrightBrowsers"
  | "puppeteerCache"
  | "unityLibrary"
  | "bunCache"
  | "denoCache"
  | "uvCache"
  | "poetryCache"
  | "vsCodeCachedData"
  | "vcpkgCache"
  | "conanCache"
  | "cmakeCache"
  | "nodeGypCache"
  | "dockerBuildxCache"
  | "androidBuildCache"
  | "dockerBuildCache";

/** M3.2: impacto de limpar um artefacto. */
export type CacheImpact = "safe" | "redownload" | "manualOnly";

export type DevNotRemovableReason =
  | "manualConfirmation"
  | "unverifiedTarget"
  | "protected"
  | "excluded";

/** Como um artefacto pode ser removido; não apagáveis nunca chegam ao executor. */
export type DevRemoval =
  | { code: "filesystem" }
  | { code: "dockerImage" }
  | { code: "dockerBuildCache" }
  | { code: "notRemovable"; reason: DevNotRemovableReason };

export interface DevArtifact {
  artifactType: DevArtifactType;
  /** Caminho no sistema de ficheiros, ou id/nome Docker (imagem/volume). */
  path: string;
  sizeBytes: number;
  /** true quando a blocklist recusa apagar (caminho protegido). */
  protected: boolean;
  removal: DevRemoval;
  /** M3.2: impacto de limpar (reconstruível, novo download ou manual). */
  impact: CacheImpact;
  /** M3.2: a ferramenta deve estar fechada antes de limpar. */
  requiresClose: boolean;
  /** M3.3: última modificação do conteúdo (ms epoch), quando conhecida. */
  lastModifiedMs: number | null;
  /** M3.2: remoção exige administrador. */
  requiresAdmin: boolean;
}

export interface DevRootReport {
  path: string;
  artifacts: DevArtifact[];
  /** Motivo de inacessibilidade (ex.: sem permissão); null quando lida. */
  error: ScanError | null;
}

export type DockerUnavailableReason =
  "notInstalled" | "daemonUnavailable" | "commandFailed" | "timeout";

export interface DockerUsage {
  sizeBytes: number;
  reclaimableBytes: number;
}

/** WP4: resumo Size/Reclaimable dos quatro blocos do `docker system df`. */
export interface DockerSummary {
  images: DockerUsage;
  containers: DockerUsage;
  localVolumes: DockerUsage;
  buildCache: DockerUsage;
}

export interface DockerReport {
  available: boolean;
  reason: DockerUnavailableReason | null;
  /** Detalhe do erro da CLI (stderr), quando existir. */
  detail: string | null;
  summary: DockerSummary | null;
  danglingImages: DevArtifact[];
  /** Entradas do build cache (`buildx du`), removíveis só por id confirmado. */
  buildCache: DevArtifact[];
  /** Volumes não utilizados — nunca apagados automaticamente. */
  unusedVolumes: DevArtifact[];
}

export interface DeveloperScanReport {
  roots: DevRootReport[];
  docker: DockerReport | null;
}

/** WP3: sugestões opcionais de raízes de projetos (nunca pré-selecionadas). */
export function suggestDeveloperRoots(roots: string[]): Promise<string[]> {
  if (isDemo) return demo.suggestRoots(roots);
  return invoke<string[]>("suggest_developer_roots", { roots });
}

/** Analisa as pastas raiz escolhidas e mede os artefactos (só leitura). */
export function analyzeDeveloperCaches(
  roots: string[],
): Promise<DeveloperScanReport> {
  if (isDemo) return demo.developer(roots);
  return invoke<DeveloperScanReport>("analyze_developer_caches", { roots, projectsOnly: true });
}

export async function analyzeGlobalCaches(): Promise<DeveloperScanReport> {
  const roots = isDemo ? await demo.globalCaches() : await invoke<DevRootReport[]>("analyze_global_caches");
  return { roots, docker: null };
}

export async function analyzeDocker(): Promise<DeveloperScanReport> {
  const docker = isDemo ? await demo.docker() : await invoke<DockerReport>("analyze_docker");
  return { roots: [], docker };
}

/** Remove imagens Docker órfãs apenas pelos ids confirmados (nunca volumes).
 * Em `simulate` não invoca `docker rmi`. */
export function deleteDockerImages(
  ids: string[],
  mode: DeleteMode,
): Promise<DeleteItemResult[]> {
  if (isDemo) return demo.removeDocker(ids, mode);
  return invoke<DeleteItemResult[]>("delete_docker_images", { ids, mode });
}

/** WP4: remove build cache apenas pelos ids confirmados (nunca `prune -a`). */
export function deleteDockerBuildCache(
  ids: string[],
  mode: DeleteMode,
): Promise<DeleteItemResult[]> {
  if (isDemo) return demo.removeDockerBuildCache(ids, mode);
  return invoke<DeleteItemResult[]>("delete_docker_build_cache", { ids, mode });
}

// Etapa 7: Dashboard e relatório (FR-15)

export type ExportErrorCode = "invalidPath" | "io";

export interface ExportError {
  code: ExportErrorCode;
}

export interface ReportExportItem {
  /** Categoria do item em PT-PT (ex.: «%TEMP% do utilizador»). */
  category: string;
  path: string;
  /** Estado em PT-PT (mapeado da UI a partir de `DeleteStatus`). */
  status: string;
  freedBytes: number;
  /** Motivo adicional do executor (ex.: stderr da CLI Docker), quando existir. */
  reason: string | null;
}

export interface ReportExport {
  /** Origem da operação (ex.: «Limpeza do Sistema»). */
  source: string;
  /** Data/hora da operação já formatada em PT-PT pela interface. */
  finishedAt: string;
  items: ReportExportItem[];
}

/** Exporta o relatório da última operação para `path` em CSV. O caminho vem
 * do diálogo nativo de gravação — a escolha é do utilizador. Só escreve o
 * ficheiro de relatório; nunca apaga nem modifica mais nada. */
export function exportReportCsv(
  report: ReportExport,
  path: string,
): Promise<void> {
  return invoke<void>("export_report_csv", { report, path });
}

// M0.3: Definições persistentes e exclusões

export interface Settings {
  /** Chave JSON em snake_case (`schema_version`) conforme contrato do núcleo. */
  schema_version: number;
  migratedLegacy: boolean;
  lightTheme: boolean;
  autoScan: boolean;
  developerRoots: string[];
  exclusions: string[];
  rememberHistory: boolean;
  /** Histórico persistido em JSON — validado com type guard ao ler na store. */
  history: unknown[];
  /** M5.2: perfil de limpeza agendada (opt-in explícito). */
  schedule: ScheduleProfile;
  /** M6.1: ponto de restauro antes de operações grandes (opt-in, por defeito desligado). */
  restorePoints: boolean;
  restoreMinItems: number;
  restoreMinBytes: number;
}

export type SettingsWarning = "corruptedReset" | "unknownSchemaReset";

export interface SettingsLoadResult {
  settings: Settings;
  warning: SettingsWarning | null;
}

export function loadSettings(): Promise<SettingsLoadResult> {
  if (isDemo) return demo.loadSettings();
  return invoke<SettingsLoadResult>("load_settings");
}

export function saveSettings(settings: Settings): Promise<Settings> {
  if (isDemo) return demo.saveSettings(settings);
  return invoke<Settings>("save_settings", { settings });
}

// M6.1: Ponto de restauro

export function getRestorePointStatus(): Promise<RestorePointStatusReport> {
  if (isDemo) return demo.getRestorePointStatus();
  return invoke<RestorePointStatusReport>("get_restore_point_status");
}

export function createRestorePoint(
  description: string,
): Promise<RestorePointStatus> {
  if (isDemo) return demo.createRestorePoint(description);
  return invoke<RestorePointStatus>("create_restore_point", { description });
}

// M0.5: Diagnóstico exportável

export interface DiagnosticExportInfo {
  path: string;
  fileCount: number;
  totalBytes: number;
}

export type DiagnosticsErrorCode = "invalidPath" | "io";

export function exportDiagnostics(path: string): Promise<DiagnosticExportInfo> {
  if (isDemo) return demo.exportDiagnostics(path);
  return invoke<DiagnosticExportInfo>("export_diagnostics", { path });
}


// M1.1/M1.2/M2.1/M2.2/M2.3/M2.4 — Fotografia, comparação, forced, traced, ícones

export interface BeginSnapshotResult {
  snapshotId: string;
}

export type SnapshotErrorCode = "io";
export type UninstallAnalysisErrorCode = "snapshotNotFound" | "io";

export type SnapshotEntryKind = "registryKey" | "registryValue" | "folder" | "shortcut";
export type AnchorGroup = "probably" | "related";

export interface SnapshotCandidate {
  kind: SnapshotEntryKind;
  /** Pasta/atalho, chave, ou `CHAVE\Valor` para valores de registo. */
  path: string;
  /** Para registo: chave (própria ou do valor). */
  keyPath?: string | null;
  valueName?: string | null;
  group: AnchorGroup;
  requiresAdmin: boolean;
  /** `Services\<token>` — remoção manual com administrador. */
  manualOnly: boolean;
  sizeBytes: number;
  firstSeenMs: number;
}

export type AnalysisSource = "snapshot" | "traced";

export interface UninstallAnalysis {
  snapshotId: string;
  source: AnalysisSource;
  traceId?: string | null;
  candidates: SnapshotCandidate[];
  filteredCount: number;
}

export interface RunningProcess {
  pid: number;
  name: string;
  path: string | null;
}

export interface TracedInstallResult {
  profileId: string;
  programName: string;
  entryCount: number;
  savedPath: string;
}

export type TraceInstallErrorCode = "invalidPath" | "spawnFailed" | "nonZeroExit" | "timeout" | "io";

/** M2.1/M2.2: tira e persiste a primeira fotografia antes da desinstalação. */
export function beginUninstallSnapshot(): Promise<BeginSnapshotResult> {
  if (isDemo) return demo.beginUninstallSnapshot();
  return invoke<BeginSnapshotResult>("begin_uninstall_snapshot");
}

/** M2.2: executáveis em execução sob a `InstallLocation` (só lista, nunca mata). */
export function listRunningUnder(
  installLocation: string | null,
): Promise<RunningProcess[]> {
  if (isDemo) return demo.listRunningUnder(installLocation);
  return invoke<RunningProcess[]>("list_running_under", { installLocation });
}

/** M2.1/M2.2/M2.3: segunda fotografia + diff + filtros (ou perfil rastreado). */
export function completeUninstallAnalysis(
  snapshotId: string,
  programName: string,
  publisher: string | null,
  installLocation: string | null,
): Promise<UninstallAnalysis> {
  if (isDemo) return demo.completeUninstallAnalysis(snapshotId, programName, installLocation);
  return invoke<UninstallAnalysis>("complete_uninstall_analysis", {
    snapshotId,
    programName,
    publisher,
    installLocation,
  });
}

/** M2.3: rastreia uma instalação escolhida pelo utilizador. */
export function runTracedInstall(
  installerPath: string,
  displayName?: string | null,
): Promise<TracedInstallResult> {
  if (isDemo) return demo.runTracedInstall(installerPath);
  return invoke<TracedInstallResult>("run_traced_install", {
    installerPath,
    displayName: displayName ?? null,
  });
}

/** M2.4: ícone do programa como data URL PNG (cache em disco); null = inicial. */
export function getProgramIcon(displayIcon: string | null): Promise<string | null> {
  if (isDemo) return demo.getProgramIcon(displayIcon);
  return invoke<string | null>("get_program_icon", { displayIcon });
}


// M3.1 — WSL2 e Docker Desktop (compactação de vhdx; nunca apaga)

export type VhdxKind = "wsl" | "dockerDesktop";

export interface VhdxDisk {
  id: string;
  label: string;
  path: string;
  sizeBytes: number;
  kind: VhdxKind;
  /** WP4: nome real da distro via registo Lxss, quando conhecido. */
  distroName?: string | null;
  /** WP4: estado reportado por `wsl -l -v`. */
  distroState?: string | null;
  /** WP4: WSL 2.4+ suporta `--set-sparse true` sem UAC. */
  sparseSupported?: boolean;
}

export type CompactStrategy = "diskpart" | "optimizeVhd";
export type CompactStep =
  | "wslFstrim"
  | "wslShutdown"
  | "diskpartCompact"
  | "optimizeVhd"
  | "wslSetSparse";
export type CompactStatus =
  | "completed"
  | "uacDeclined"
  | "timedOut"
  | "launchFailed"
  | "workerFailed"
  | "invalidDisk";

export interface StepOutcome {
  step: CompactStep;
  ok: boolean;
  exitCode: number | null;
}

export interface CompactRunResult {
  status: CompactStatus;
  diskId: string;
  path: string;
  strategy: CompactStrategy;
  beforeBytes: number;
  afterBytes: number;
  savedBytes: number;
  steps: StepOutcome[];
}

export function listVhdxDisks(): Promise<VhdxDisk[]> {
  if (isDemo) return demo.listVhdxDisks();
  return invoke<VhdxDisk[]>("list_vhdx_disks");
}

export function compactVhdx(disk: VhdxDisk): Promise<CompactRunResult> {
  if (isDemo) return demo.compactVhdx(disk);
  return invoke<CompactRunResult>("compact_vhdx", { disk });
}

/** WP4: ativa `--set-sparse true` sem UAC (WSL 2.4+). */
export function enableVhdxSparse(disk: VhdxDisk): Promise<boolean> {
  if (isDemo) return demo.enableVhdxSparse(disk);
  return invoke<boolean>("enable_vhdx_sparse", { disk });
}

// M4.2 — Comparar varrimentos

export interface DiskScanMeta {
  id: string;
  root: string;
  scannedAtMs: number;
  totalBytes: number;
  fileCount: number;
  backend: ScanBackend;
}

export interface FolderDelta {
  path: string;
  fromBytes: number;
  toBytes: number;
  deltaBytes: number;
}

export interface FileDelta {
  path: string;
  fromBytes: number;
  toBytes: number;
  deltaBytes: number;
}

export interface DiskComparison {
  root: string;
  from: DiskScanMeta;
  to: DiskScanMeta;
  totalDeltaBytes: number;
  fileCountDelta: number;
  folders: FolderDelta[];
  grownFiles: FileDelta[];
}

export type ScanCompareErrorCode = "scanNotFound" | "io";

export function listDiskScans(): Promise<DiskScanMeta[]> {
  if (isDemo) return demo.listDiskScans();
  return invoke<DiskScanMeta[]>("list_disk_scans");
}

export function compareDiskScans(
  fromId: string,
  toId: string,
): Promise<DiskComparison> {
  if (isDemo) return demo.compareDiskScans(fromId, toId);
  return invoke<DiskComparison>("compare_disk_scans", { fromId, toId });
}

// M5.1 — Limpeza por aplicação (regras declarativas no Rust; a remoção
// reutiliza `deleteItems` — não há caminho de remoção paralelo)

/** M5.1: nível de risco de uma pasta de limpeza por aplicação. */
export type AppRuleRisk = "cache" | "review";

export interface AppCleanupItem {
  appId: string;
  path: string;
  sizeBytes: number;
  /** Última modificação do conteúdo (ms epoch), quando conhecida. */
  lastModifiedMs: number | null;
  risk: AppRuleRisk;
  requiresClose: boolean;
  /** true quando a blocklist recusa apagar (caminho protegido). */
  protected: boolean;
  /** true quando o utilizador excluiu este caminho nas definições. */
  excluded: boolean;
}

export interface AppCleanupGroup {
  appId: string;
  /** Nome de marca (não é texto PT-PT; apresentado tal como vem). */
  displayName: string;
  requiresClose: boolean;
  items: AppCleanupItem[];
  totalBytes: number;
}

export interface AppCleanupReport {
  /** Só aplicações com pelo menos uma pasta existente. */
  apps: AppCleanupGroup[];
  totalBytes: number;
}

/** M5.1: mede as pastas de cache das aplicações conhecidas (só leitura). */
export function analyzeAppCleanup(): Promise<AppCleanupReport> {
  if (isDemo) return demo.appCleanup();
  return invoke<AppCleanupReport>("analyze_app_cleanup");
}

/** M5.1: executáveis em execução de uma aplicação (só lista, nunca mata). */
export function listAppProcesses(appId: string): Promise<RunningProcess[]> {
  if (isDemo) return demo.appProcesses(appId);
  return invoke<RunningProcess[]>("list_app_processes", { appId });
}

// M5.2 — Limpeza agendada (opt-in, Task Scheduler)

export type ScheduleFrequency = "daily" | "weekly";
export type ScheduleWeekday = "mon" | "tue" | "wed" | "thu" | "fri" | "sat" | "sun";
export type ScheduleCategory = "userTemp" | "browserCache" | "recycleBin";
export type ScheduleDeleteMode = "recycle" | "permanent";
export type ScheduleErrorCode = "io" | "schtasksFailed" | "invalidProfile" | "exeNotFound";
export type ScheduleRunStatus = "completed" | "timedOut" | "launchFailed" | "workerFailed" | "invalidProfile";

export interface ScheduleProfile {
  enabled: boolean;
  frequency: ScheduleFrequency;
  weekday: ScheduleWeekday | null;
  time: string;
  categories: ScheduleCategory[];
  deleteMode: ScheduleDeleteMode;
}

export interface AutoCategoryError {
  category: ScheduleCategory;
  error: ScanError;
}

export interface AutoCleanupReport {
  version: number;
  id: string;
  profileId: string;
  startedAtMs: number;
  finishedAtMs: number;
  deleteMode: ScheduleDeleteMode;
  categories: ScheduleCategory[];
  itemCount: number;
  freedBytes: number;
  failedCount: number;
  categoryErrors: AutoCategoryError[];
  results: DeleteItemResult[];
}

export interface AutoReportFailure {
  path: string;
  status: DeleteStatus;
  reason: DeleteReason | null;
  detail?: string | null;
}

export interface AutoReportSummary {
  reportId: string;
  reportPath: string;
  startedAtMs: number;
  finishedAtMs: number;
  deleteMode: ScheduleDeleteMode;
  categories: ScheduleCategory[];
  itemCount: number;
  deletedCount: number;
  recycledCount: number;
  protectedCount: number;
  failedCount: number;
  freedBytes: number;
  movedBytes: number;
  failures: AutoReportFailure[];
}

export interface ScheduleInfo {
  profile: ScheduleProfile;
  taskName: string;
  taskRegistered: boolean;
  nextRunAtMs: number | null;
  lastReport: AutoReportSummary | null;
}

export interface ScheduleSaveResult {
  profile: ScheduleProfile;
  taskRegistered: boolean;
  error: ScheduleErrorCode | null;
  detail?: string | null;
}

export interface ScheduleRemoveResult {
  taskRemoved: boolean;
  profile: ScheduleProfile;
  error: ScheduleErrorCode | null;
  detail?: string | null;
}

export interface ScheduleRunResult {
  status: ScheduleRunStatus;
  report: AutoCleanupReport | null;
}

export function getScheduleInfo(): Promise<ScheduleInfo> {
  if (isDemo) return demo.getScheduleInfo();
  return invoke<ScheduleInfo>("get_schedule_info");
}

export function saveSchedule(profile: ScheduleProfile): Promise<ScheduleSaveResult> {
  if (isDemo) return demo.saveSchedule(profile);
  return invoke<ScheduleSaveResult>("save_schedule", { profile });
}

export function removeSchedule(): Promise<ScheduleRemoveResult> {
  if (isDemo) return demo.removeSchedule();
  return invoke<ScheduleRemoveResult>("remove_schedule");
}

export function sameSchedule(a: ScheduleProfile, b: ScheduleProfile): boolean {
  return a.enabled === b.enabled && a.frequency === b.frequency && a.weekday === b.weekday &&
    a.time === b.time && a.deleteMode === b.deleteMode && a.categories.join() === b.categories.join();
}

export async function runScheduleNow(expected: ScheduleProfile): Promise<ScheduleRunResult> {
  if (isDemo) {
    const { profile } = await demo.getScheduleInfo();
    if (!sameSchedule(profile, expected) ||
        (profile.deleteMode === "recycle" && profile.categories.includes("recycleBin"))) {
      return { status: "invalidProfile", report: null };
    }
    return demo.runScheduleNow();
  }
  return invoke<ScheduleRunResult>("run_schedule_now", { expected });
}
