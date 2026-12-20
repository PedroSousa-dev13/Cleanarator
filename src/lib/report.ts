// Agregação e exportação do relatório da última operação (FR-15). Puro e sem
// dependências de runtime além do i18n — isoladamente verificável.

import type { LastOperation, LastOperationItem } from "../state/lastOperation";
import type { ReportExport } from "../api";
import { DELETE_STATUS_MESSAGES } from "../i18n/messages";
import { formatDateTime } from "./format";

export interface CategoryGroup {
  category: string;
  deleted: number;
  failed: number;
  freedBytes: number;
}

export interface OperationSummary {
  freedBytes: number;
  deletedCount: number;
  failedCount: number;
  byCategory: CategoryGroup[];
  /** Itens não apagados, com o motivo — nunca silenciados. */
  failures: LastOperationItem[];
}

/** Agrega a operação: totais, detalhe por categoria e lista de falhas. */
export function summarizeOperation(
  operation: LastOperation | null,
): OperationSummary | null {
  if (!operation) return null;

  let freedBytes = 0;
  let deletedCount = 0;
  const groups = new Map<string, CategoryGroup>();
  const failures: LastOperationItem[] = [];

  for (const item of operation.items) {
    const group =
      groups.get(item.category) ??
      { category: item.category, deleted: 0, failed: 0, freedBytes: 0 };
    if (item.status === "deleted") {
      deletedCount += 1;
      freedBytes += item.freedBytes;
      group.deleted += 1;
      group.freedBytes += item.freedBytes;
    } else {
      group.failed += 1;
      failures.push(item);
    }
    groups.set(item.category, group);
  }

  return {
    freedBytes,
    deletedCount,
    failedCount: operation.items.length - deletedCount,
    byCategory: [...groups.values()],
    failures,
  };
}

/** Payload da exportação CSV: estados e motivos já em PT-PT (i18n numa só
 * fonte — o núcleo só escreve o CSV). */
export function toExportPayload(operation: LastOperation): ReportExport {
  return {
    source: operation.source,
    finishedAt: formatDateTime(operation.finishedAt),
    items: operation.items.map((item) => ({
      category: item.category,
      path: item.path,
      status: DELETE_STATUS_MESSAGES[item.status],
      freedBytes: item.freedBytes,
      reason: item.status === "deleted" ? null : item.detail,
    })),
  };
}