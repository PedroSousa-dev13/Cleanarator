import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type ItemKind = "file" | "directory";

export interface ScannedItem {
  path: string;
  kind: ItemKind;
  sizeBytes: number;
}

export type ScanErrorCode =
  | "invalidPath"
  | "notFound"
  | "notADirectory"
  | "accessDenied"
  | "io";

export interface ScanError {
  code: ScanErrorCode;
}

export interface InstalledProgram {
  name: string;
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
  return invoke<InstalledProgram[]>("list_installed_programs");
}

export function scanItems(path: string): Promise<ScannedItem[]> {
  return invoke<ScannedItem[]>("scan_items", { path });
}

export function deleteItems(paths: string[]): Promise<DeleteItemResult[]> {
  return invoke<DeleteItemResult[]>("delete_items", { paths });
}

export function onDeleteProgress(
  handler: (event: DeleteProgressEvent) => void,
): Promise<UnlistenFn> {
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
  return invoke<CategoryReport[]>("analyze_system_clean");
}

/** Executa o desinstalador oficial e aguarda o fim (FR-02). */
export function uninstallProgram(uninstallString: string): Promise<UninstallResult> {
  return invoke<UninstallResult>("uninstall_program", { uninstallString });
}

/** Deteta resíduos típicos de um programa (FR-03). Só leitura. */
export function detectResiduals(programName: string): Promise<Residual[]> {
  return invoke<Residual[]>("detect_residuals", { programName });
}

/** Apaga apenas as chaves de registo da lista confirmada (FR-04). */
export function deleteRegistryResiduals(keys: string[]): Promise<DeleteItemResult[]> {
  return invoke<DeleteItemResult[]>("delete_registry_residuals", { keys });
}