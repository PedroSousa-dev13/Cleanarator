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

// Etapa 4: Desinstalação e resíduos (FR-02, FR-03)

export type UninstallStatus =
  | "success"
  | "failed"
  | "noUninstallString"
  | "userCancelled";

export interface UninstallResult {
  programName: string;
  status: UninstallStatus;
  exitCode: number | null;
  errorMessage: string | null;
}

export type ResidualType =
  | "programFilesFolder"
  | "programFiles86Folder"
  | "localAppDataFolder"
  | "roamingAppDataFolder"
  | "registryUninstallKey";

export interface Residual {
  path: string;
  type: ResidualType;
}

export interface ResidualGroup {
  type: string;
  items: Residual[];
}

export interface ResidualDetection {
  programName: string;
  programVersion: string | null;
  residuals: Residual[];
  grouped: ResidualGroup[];
}

export type UninstallPhase = "starting" | "running" | "detectingResiduals" | "complete";

export interface UninstallProgressEvent {
  phase: UninstallPhase;
  done: number;
  total: number;
  currentItem: string | null;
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

// Etapa 4 API functions

export function uninstallProgram(
  programName: string,
  uninstallString: string,
  timeoutSeconds: number,
): Promise<UninstallResult> {
  return invoke<UninstallResult>("uninstall_program", {
    programName,
    uninstallString,
    timeoutSeconds,
  });
}

export function detectResiduals(
  programName: string,
  programVersion: string | null = null,
): Promise<ResidualDetection> {
  return invoke<ResidualDetection>("detect_residuals", {
    programName,
    programVersion,
  });
}

export function onUninstallProgress(
  handler: (event: UninstallProgressEvent) => void,
): Promise<UnlistenFn> {
  return listen<UninstallProgressEvent>("uninstall:progress", (event) =>
    handler(event.payload),
  );
}

export function onUninstallResiduals(
  handler: (event: ResidualDetection) => void,
): Promise<UnlistenFn> {
  return listen<ResidualDetection>("uninstall:residuals", (event) =>
    handler(event.payload),
  );
}