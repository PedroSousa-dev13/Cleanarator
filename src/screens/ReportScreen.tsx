import { useMemo, useState } from "react";
import { save } from "@tauri-apps/plugin-dialog";
import { Screen } from "../components/Screen";
import { useLastOperation } from "../state/lastOperation";
import { DELETE_STATUS_MESSAGES, REPORT_MESSAGES } from "../i18n/messages";
import { formatDateTime, formatSize } from "../lib/format";
import { summarizeOperation, toExportPayload } from "../lib/report";
import { exportReportCsv, type ExportErrorCode } from "../api";

/** Estado do botão de exportação: nada / a gravar / gravado / falhou. */
type ExportState =
  | { kind: "idle" }
  | { kind: "saving" }
  | { kind: "done"; path: string }
  | { kind: "error"; code: ExportErrorCode };

/** Vista Relatório (FR-15): a última operação de limpeza — espaço total
 * libertado, detalhe por categoria e falhas com motivo (nunca silenciadas).
 * Só leitura: nenhuma ação daqui apaga nada. */
export function ReportScreen() {
  const operation = useLastOperation((state) => state.operation);
  const [exportState, setExportState] = useState<ExportState>({ kind: "idle" });

  const summary = useMemo(() => summarizeOperation(operation), [operation]);

  if (!operation || !summary) {
    return (
      <Screen id="relatorio">
        <p className="panel empty">
          <strong>{REPORT_MESSAGES.emptyTitle}. </strong>
          {REPORT_MESSAGES.emptyBody}
        </p>
      </Screen>
    );
  }

  async function handleExport() {
    if (!operation) return;
    setExportState({ kind: "saving" });
    try {
      const path = await save({
        title: REPORT_MESSAGES.exportDialogTitle,
        defaultPath: "relatorio-cleanarator.csv",
        filters: [{ name: "CSV", extensions: ["csv"] }],
      });
      // Cancelar o diálogo não é um erro: volta ao estado inicial.
      if (path === null) {
        setExportState({ kind: "idle" });
        return;
      }
      await exportReportCsv(toExportPayload(operation), path);
      setExportState({ kind: "done", path });
    } catch (error) {
      setExportState({ kind: "error", code: exportErrorCode(error) });
    }
  }

  return (
    <Screen id="relatorio">
      <section className="panel report-total" aria-live="polite">
        <h3>{REPORT_MESSAGES.title}</h3>
        <p className="dim report-source">
          {operation.source} · {formatDateTime(operation.finishedAt)}
        </p>
        <p className="report-freed">{REPORT_MESSAGES.freed(formatSize(summary.freedBytes))}</p>
        <p>{REPORT_MESSAGES.summary(summary.deletedCount, summary.failedCount)}</p>

        <div className="report-actions">
          <button
            type="button"
            className="btn"
            disabled={exportState.kind === "saving"}
            onClick={() => void handleExport()}
          >
            {REPORT_MESSAGES.exportButton}
          </button>
          {exportState.kind === "saving" && (
            <p role="status" aria-live="polite" className="dim">
              {REPORT_MESSAGES.exporting}
            </p>
          )}
          {exportState.kind === "done" && (
            <p role="status" aria-live="polite" className="ok">
              {REPORT_MESSAGES.exported(exportState.path)}
            </p>
          )}
          {exportState.kind === "error" && (
            <p role="alert" className="fail">
              {exportState.code === "invalidPath"
                ? REPORT_MESSAGES.exportErrorInvalidPath
                : REPORT_MESSAGES.exportErrorIo}
            </p>
          )}
        </div>
      </section>

      <section className="panel report-categories">
        <h3>{REPORT_MESSAGES.byCategory}</h3>
        <div className="table-wrap">
          <table className="report">
            <thead>
              <tr>
                <th scope="col">{REPORT_MESSAGES.categoryColumns.category}</th>
                <th scope="col">{REPORT_MESSAGES.categoryColumns.deleted}</th>
                <th scope="col">{REPORT_MESSAGES.categoryColumns.failed}</th>
                <th scope="col">{REPORT_MESSAGES.categoryColumns.freed}</th>
              </tr>
            </thead>
            <tbody>
              {summary.byCategory.map((group) => (
                <tr key={group.category}>
                  <td>{group.category}</td>
                  <td>{group.deleted}</td>
                  <td className={group.failed > 0 ? "fail" : undefined}>{group.failed}</td>
                  <td>{formatSize(group.freedBytes)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </section>

      <section className="panel report-failures" aria-live="polite">
        <h3>{REPORT_MESSAGES.failuresTitle}</h3>
        {summary.failures.length === 0 ? (
          <p className="dim">{REPORT_MESSAGES.failuresNone}</p>
        ) : (
          <ul>
            {summary.failures.map((item) => (
              <li key={item.path}>
                <span className="path">{item.path}</span>
                <span className="dim">
                  {" "}
                  — {item.detail ?? DELETE_STATUS_MESSAGES[item.status]}
                </span>
              </li>
            ))}
          </ul>
        )}
      </section>
    </Screen>
  );
}

function exportErrorCode(error: unknown): ExportErrorCode {
  return (error as { code?: unknown } | null)?.code === "invalidPath"
    ? "invalidPath"
    : "io";
}