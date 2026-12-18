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