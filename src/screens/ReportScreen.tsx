import { useCurrentView } from "../state/useCurrentView";
import { useMemo, useState } from "react";
import { save } from "@tauri-apps/plugin-dialog";
import { Screen } from "../components/Screen";
import { useLastOperation } from "../state/lastOperation";
import { DELETE_STATUS_MESSAGES, REPORT_MESSAGES } from "../i18n/messages";
import { formatDateTime, formatSize } from "../lib/format";
import { summarizeOperation, toExportPayload } from "../lib/report";
import { isDemo, exportReportCsv, type ExportErrorCode } from "../api";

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
  const { operation, history, select, storageError } = useLastOperation();
  const details = useCurrentView((s) => s.section === "items");
  const uninstall = operation?.source.startsWith("Desinstalação");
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
      if (isDemo) {
        const data = toExportPayload(operation);
        const quote = (v: string | number | null) =>
          '"' + String(v ?? "").replace(/"/g, '""') + '"';
        const rows = [
          ["Categoria", "Caminho", "Estado", "Bytes", "Motivo"],
          ...data.items.map((item) => [
            item.category,
            item.path,
            item.status,
            item.freedBytes,
            item.reason,
          ]),
        ];
        const url = URL.createObjectURL(
          new Blob(
            [
              "\ufeff" +
                rows.map((row) => row.map(quote).join(";")).join("\r\n"),
            ],
            { type: "text/csv;charset=utf-8" },
          ),
        );
        const a = document.createElement("a");
        a.download = "relatorio-cleanarator.csv";
        a.href = url;
        a.click();
        setTimeout(() => URL.revokeObjectURL(url), 1000);
        setExportState({ kind: "done", path: a.download });
        return;
      }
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
      {storageError && (
        <p className="fail" role="alert">
          {storageError}
        </p>
      )}
      <select
        aria-label="Operação"
        value={history.indexOf(operation)}
        onChange={(event) => {
          select(history[Number(event.target.value)]);
          setExportState({ kind: "idle" });
        }}
      >
        {history.map((op, index) => (
          <option key={op.finishedAt} value={index}>
            {formatDateTime(op.finishedAt)} · {op.source}
          </option>
        ))}
      </select>
      {details ? (
        <div className="panel table-wrap">
          <table className="report">
            <thead>
              <tr>
                <th>Categoria</th>
                <th>Item</th>
                <th>Estado</th>
                <th>Libertado</th>
              </tr>
            </thead>
            <tbody>
              {operation.items.map((item, i) => (
                <tr key={i}>
                  <td>{item.category}</td>
                  <td className="path">{item.path}</td>
                  <td>
                    {DELETE_STATUS_MESSAGES[item.status]} {item.detail}
                  </td>
                  <td>{formatSize(item.freedBytes)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      ) : (
        <>
          <section className="panel report-total" aria-live="polite">
            <h3>{REPORT_MESSAGES.title}</h3>
            <p className="dim report-source">
              {operation.source} · {formatDateTime(operation.finishedAt)}
            </p>
            <p className="report-freed">
              {uninstall
                ? summary.failedCount
                  ? "Desinstalação não confirmada"
                  : "Desinstalação concluída"
                : REPORT_MESSAGES.freed(formatSize(summary.freedBytes))}
            </p>
            {!uninstall && (
              <p>
                {REPORT_MESSAGES.summary(
                  summary.deletedCount,
                  summary.failedCount,
                )}
              </p>
            )}

            {operation.items
              .filter((item) => item.detail?.startsWith("Cópia: "))
              .map((item) => (
                <p className="path" key={item.path}>
                  {item.path} — {item.detail}
                </p>
              ))}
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

          {!uninstall && (
            <section className="panel report-categories">
              <h3>{REPORT_MESSAGES.byCategory}</h3>
              <div className="table-wrap">
                <table className="report">
                  <thead>
                    <tr>
                      <th scope="col">
                        {REPORT_MESSAGES.categoryColumns.category}
                      </th>
                      <th scope="col">
                        {REPORT_MESSAGES.categoryColumns.deleted}
                      </th>
                      <th scope="col">
                        {REPORT_MESSAGES.categoryColumns.failed}
                      </th>
                      <th scope="col">
                        {REPORT_MESSAGES.categoryColumns.freed}
                      </th>
                    </tr>
                  </thead>
                  <tbody>
                    {summary.byCategory.map((group) => (
                      <tr key={group.category}>
                        <td>{group.category}</td>
                        <td>{group.deleted}</td>
                        <td className={group.failed > 0 ? "fail" : undefined}>
                          {group.failed}
                        </td>
                        <td>{formatSize(group.freedBytes)}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </section>
          )}

          <section className="panel report-failures" aria-live="polite">
            <h3>{REPORT_MESSAGES.failuresTitle}</h3>
            {summary.failures.length === 0 ? (
              <p className="dim">
                {uninstall ? "Sem falhas." : REPORT_MESSAGES.failuresNone}
              </p>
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
        </>
      )}
    </Screen>
  );
}

function exportErrorCode(error: unknown): ExportErrorCode {
  return (error as { code?: unknown } | null)?.code === "invalidPath"
    ? "invalidPath"
    : "io";
}
