// Agregação pura do dashboard (FR-15): soma o espaço recuperável de cada
// categoria a partir das análises em cache. Sem dependências de runtime —
// só tipos — para ficar isoladamente verificável.

import type { CategoryReport, DeveloperScanReport, Residual } from "../api";

/** Espaço recuperável de uma categoria: [nº de itens, bytes]. */
export interface Recoverable {
  count: number;
  bytes: number;
}

/** Soma recuperável da limpeza do sistema: itens não protegidos (o que a app
 * consegue de facto apagar após confirmação). */
export function sumSystemRecoverable(reports: CategoryReport[]): Recoverable {
  let count = 0;
  let bytes = 0;
  for (const report of reports) {
    for (const item of report.items) {
      if (item.protected) continue;
      count += 1;
      bytes += item.sizeBytes;
    }
  }
  return { count, bytes };
}

/** Soma recuperável developer: artefactos apagáveis (blocklist e remoção
 * excluídas). Volumes Docker nunca contam — exigem confirmação manual. */
export function sumDeveloperRecoverable(report: DeveloperScanReport | null): Recoverable {
  if (!report) return { count: 0, bytes: 0 };
  const artifacts = [
    ...report.roots.flatMap((root) => root.artifacts),
    ...(report.docker?.danglingImages ?? []),
  ];
  let count = 0;
  let bytes = 0;
  for (const artifact of artifacts) {
    if (artifact.protected || artifact.removal.code === "notRemovable") continue;
    count += 1;
    bytes += artifact.sizeBytes;
  }
  return { count, bytes };
}

/** Soma recuperável de resíduos: todos os itens detectados (chaves de
 * registo contam como itens, 0 bytes). */
export function sumResidualRecoverable(items: Residual[]): Recoverable {
  let bytes = 0;
  for (const item of items) {
    bytes += item.sizeBytes;
  }
  return { count: items.length, bytes };
}