import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import * as demo from "./demo";
export const isDemo = !isTauri();
export interface Capacity {
  root: string;
  totalBytes: number;
  freeBytes: number;
}
export interface DiskReport {
  items: ScannedItem[];
  largest: ScannedItem[];
  totalBytes: number;
  fileCount: number;
  skipped: number;
  omitted: number;
}
export const diskCapacity = async (): Promise<Capacity> =>
  isDemo ? demo.capacity() : invoke("disk_capacity");
export const analyzeDisk = async (path: string): Promise<DiskReport> =>
  isDemo ? demo.disk(path) : invoke("analyze_disk", { path });
export const cancelDiskScan = async () => {
  if (!isDemo) await invoke("cancel_disk_scan");
};

export type ItemKind = "file" | "directory";

export interface ScannedItem {
  path: string;
  kind: ItemKind;
  sizeBytes: number;
}

export type ScanErrorCode =
  "invalidPath" | "notFound" | "notADirectory" | "accessDenied" | "io";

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
}

export type InventoryErrorCode = "accessDenied" | "io";

export interface InventoryError {
  code: InventoryErrorCode;
}

export type DeleteStatus =
  | "deleted"
  | "protected"
  | "permissionDenied"
  | "inUse"
  | "notFound"
  | "failed";

export interface DeleteItemResult {
  path: string;
  freedBytes: number;
  status: DeleteStatus;
  /** Motivo adicional do executor (ex.: stderr da CLI Docker), quando existir. */
  detail?: string | null;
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
  | "registryUninstallKey";

export interface Residual {
  path: string;
  residualType: ResidualType;
  /** Bytes ocupados; 0 para chaves de registo. */
  sizeBytes: number;
}

export function listInstalledPrograms(): Promise<InstalledProgram[]> {
  if (isDemo) return demo.inventory();
  return invoke<InstalledProgram[]>("list_installed_programs");
}

export function scanItems(path: string): Promise<ScannedItem[]> {
  return invoke<ScannedItem[]>("scan_items", { path });
}

export function deleteItems(paths: string[]): Promise<DeleteItemResult[]> {
  if (isDemo) return demo.remove(paths);
  return invoke<DeleteItemResult[]>("delete_items", { paths });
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
}

export interface CategoryReport {
  id: CleanCategoryId;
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

/** Deteta resíduos típicos de um programa (FR-03). Só leitura. */
export function detectResiduals(programName: string): Promise<Residual[]> {
  if (isDemo) return demo.residuals(programName);
  return invoke<Residual[]>("detect_residuals", { programName });
}

/** Apaga apenas as chaves de registo da lista confirmada (FR-04). */
export function deleteRegistryResiduals(
  keys: string[],
): Promise<DeleteItemResult[]> {
  if (isDemo) return demo.remove(keys);
  return invoke<DeleteItemResult[]>("delete_registry_residuals", { keys });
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
  | "nodeModules"
  | "npmCache"
  | "pnpmStore"
  | "yarnCache"
  | "dockerImage"
  | "dockerVolume";

export type DevNotRemovableReason = "manualConfirmation" | "unverifiedTarget" | "protected";

/** Como um artefacto pode ser removido; não apagáveis nunca chegam ao executor. */
export type DevRemoval =
  | { code: "filesystem" }
  | { code: "dockerImage" }
  | { code: "notRemovable"; reason: DevNotRemovableReason };

export interface DevArtifact {
  artifactType: DevArtifactType;
  /** Caminho no sistema de ficheiros, ou id/nome Docker (imagem/volume). */
  path: string;
  sizeBytes: number;
  /** true quando a blocklist recusa apagar (caminho protegido). */
  protected: boolean;
  removal: DevRemoval;
}

export interface DevRootReport {
  path: string;
  artifacts: DevArtifact[];
  /** Motivo de inacessibilidade (ex.: sem permissão); null quando lida. */
  error: ScanError | null;
}

export type DockerUnavailableReason =
  "notInstalled" | "daemonUnavailable" | "commandFailed" | "timeout";

export interface DockerReport {
  available: boolean;
  reason: DockerUnavailableReason | null;
  /** Detalhe do erro da CLI (stderr), quando existir. */
  detail: string | null;
  danglingImages: DevArtifact[];
  /** Volumes não utilizados — nunca apagados automaticamente. */
  unusedVolumes: DevArtifact[];
}

export interface DeveloperScanReport {
  roots: DevRootReport[];
  docker: DockerReport | null;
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

/** Apaga imagens Docker órfãs apenas pelos ids confirmados (nunca volumes). */
export function deleteDockerImages(ids: string[]): Promise<DeleteItemResult[]> {
  if (isDemo) return demo.remove(ids);
  return invoke<DeleteItemResult[]>("delete_docker_images", { ids });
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
