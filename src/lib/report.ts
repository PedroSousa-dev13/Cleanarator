// Agregação e exportação do relatório da última operação (FR-15, M0.2). Puro e
// sem dependências de runtime além do i18n — isoladamente verificável.
//
// M0.2: "reciclado" e "simulado" NÃO são falhas nem contam como espaço
// libertado. O espaço só é libertado por remoções permanentes efetivas.

import type { LastOperation, LastOperationItem } from "../state/lastOperation";
import type { ReportExport } from "../api";
import {
  DELETE_REASON_MESSAGES,
  DELETE_STATUS_MESSAGES,
} from "../i18n/messages";
import { formatDateTime } from "./format";

export interface CategoryGroup {
  category: string;
  deleted: number;
  recycled: number;
  simulated: number;
  failed: number;
  freedBytes: number;
}

export interface OperationSummary {
  freedBytes: number;
  recycledBytes: number;
  simulatedBytes: number;
  deletedCount: number;
  recycledCount: number;
  simulatedCount: number;
  failedCount: number;
  byCategory: CategoryGroup[];
  /** Itens não concluídos (falhas/protegidos/recusas UAC), com motivo. */
  failures: LastOperationItem[];
}

export function isCompletedStatus(status: LastOperationItem["status"]): boolean {
  return status === "deleted" || status === "recycled" || status === "simulated";
}

/** Motivo legível em PT-PT a partir do código tipado ou do detail técnico. */
export function resultReasonText(item: {
  status: LastOperationItem["status"];
  reason?: LastOperationItem["reason"];
  detail?: string | null;
}): string | null {
  if (item.reason) {
    const mapped = DELETE_REASON_MESSAGES[item.reason];
    // Para cópia de registo o `detail` é apenas o caminho do ficheiro .reg.
    if (item.reason === "registryBackupSaved" && item.detail) {
      return `${mapped} (${item.detail})`;
    }
    return mapped;
  }
  if (!isCompletedStatus(item.status) && item.detail) return item.detail;
  return null;
}

/** Agrega a operação: totais (libertado vs. reciclado vs. simulado), detalhe
 * por categoria e lista de falhas — nunca confundindo reciclado com libertado. */
export function summarizeOperation(
  operation: LastOperation | null,
): OperationSummary | null {
  if (!operation) return null;

  let freedBytes = 0;
  let recycledBytes = 0;
  let simulatedBytes = 0;
  let deletedCount = 0;
  let recycledCount = 0;
  let simulatedCount = 0;
  const groups = new Map<string, CategoryGroup>();
  const failures: LastOperationItem[] = [];

  for (const item of operation.items) {
    const group =
      groups.get(item.category) ??
      {
        category: item.category,
        deleted: 0,
        recycled: 0,
        simulated: 0,
        failed: 0,
        freedBytes: 0,
      };
    if (item.status === "deleted") {
      deletedCount += 1;
      freedBytes += item.freedBytes;
      group.deleted += 1;
      group.freedBytes += item.freedBytes;
    } else if (item.status === "recycled") {
      recycledCount += 1;
      recycledBytes += item.sizeBytes ?? 0;
      group.recycled += 1;
    } else if (item.status === "simulated") {
      simulatedCount += 1;
      simulatedBytes += item.sizeBytes ?? 0;
      group.simulated += 1;
    } else {
      group.failed += 1;
      failures.push(item);
    }
    groups.set(item.category, group);
  }

  return {
    freedBytes,
    recycledBytes,
    simulatedBytes,
    deletedCount,
    recycledCount,
    simulatedCount,
    failedCount: failures.length,
    byCategory: [...groups.values()],
    failures,
  };
}

/** Payload da exportação CSV: estados e motivos já em PT-PT (i18n numa só
 * fonte — o núcleo só escreve o CSV). `freedBytes` reflete apenas libertação
 * real; para reciclados/simulados a coluna Motivo explica a situação. */
export function toExportPayload(operation: LastOperation): ReportExport {
  return {
    source: operation.source,
    finishedAt: formatDateTime(operation.finishedAt),
    items: operation.items.map((item) => {
      let reason = resultReasonText(item);
      if (!reason && item.status === "recycled") reason = DELETE_STATUS_MESSAGES.recycled;
      if (!reason && item.status === "simulated") reason = DELETE_STATUS_MESSAGES.simulated;
      return {
        category: item.category,
        path: item.path,
        status: DELETE_STATUS_MESSAGES[item.status],
        freedBytes: item.freedBytes,
        reason,
      };
    }),
  };
}
