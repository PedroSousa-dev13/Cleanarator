import { useEffect, useMemo, useState } from "react";
import {
  deleteItems,
  deleteRegistryResiduals,
  detectResiduals,
  listInstalledPrograms,
  uninstallProgram,
  type DeleteItemResult,
  type InstalledProgram,
  type InventoryErrorCode,
  type Residual,
  type ResidualType,
  type UninstallResult,
} from "../api";
import {
  DELETE_DIALOG_MESSAGES,
  DELETE_STATUS_MESSAGES,
  INVENTORY_ERROR_MESSAGES,
  PROGRAMS_MESSAGES,
  RESIDUALS_CATEGORY_LABEL,
  RESIDUAL_TYPE_LABELS,
  UNINSTALL_FAILURE_MESSAGES,
  UNINSTALL_MESSAGES,
  UNINSTALL_STATUS_MESSAGES,
} from "../i18n/messages";
import { Screen } from "../components/Screen";
import { useLastOperation } from "../state/lastOperation";
import { useResidualAnalysis } from "../state/residuals";

type ProgramsState =
  | { kind: "loading" }
  | { kind: "ready"; programs: InstalledProgram[] }
  | { kind: "error"; code: InventoryErrorCode };

/** Estado da linha enquanto há desinstalação a correr ou resultado recente. */
type RowStatus =
  | { kind: "uninstalling" }
  | { kind: "done"; text: string; ok: boolean };

/** Painel de resíduos de um programa (um programa de cada vez). */
type ResidualPanel =
  | { program: InstalledProgram; phase: "detecting" }
  | { program: InstalledProgram; phase: "ready"; items: Residual[] };

type Report = { programName: string; results: DeleteItemResult[] };

const dateFormatter = new Intl.DateTimeFormat("pt-PT", {
  day: "2-digit",
  month: "2-digit",
  year: "numeric",
});

function inventoryErrorCode(error: unknown): InventoryErrorCode {
  return (error as { code?: unknown } | null)?.code === "accessDenied"
    ? "accessDenied"
    : "io";
}

/// Pesquisa sem distinguir maiúsculas nem acentos (PT-PT).
function searchKey(value: string): string {
  return value
    .toLowerCase()
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "");
}

function rowKey(program: InstalledProgram): string {
  return [
    program.name,
    program.publisher,
    program.version,
    program.installDate,
    program.uninstallString,
  ].join("\u0000");
}

/** Linha de desinstalação a executar: UninstallString preferida, senão a
 * silenciosa (QuietUninstallString). `null` quando não há desinstalador. */
function uninstallLine(program: InstalledProgram): string | null {
  return program.uninstallString ?? program.quietUninstallString ?? null;
}

function formatInstallDate(installDate: string | null): string {
  if (!installDate) return PROGRAMS_MESSAGES.notAvailable;
  const parsed = new Date(`${installDate}T00:00:00`);
  return Number.isNaN(parsed.getTime())
    ? PROGRAMS_MESSAGES.notAvailable
    : dateFormatter.format(parsed);
}

function cellValue(value: string | null): string {
  return value ?? PROGRAMS_MESSAGES.notAvailable;
}

function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let value = bytes / 1024;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value.toLocaleString("pt-PT", { maximumFractionDigits: 1 })} ${units[unit]}`;
}

function uninstallResultText(result: UninstallResult): RowStatus {
  if (result.status === "success") {
    return { kind: "done", text: UNINSTALL_STATUS_MESSAGES.success, ok: true };
  }
  if (result.status === "noUninstallString") {
    return { kind: "done", text: UNINSTALL_STATUS_MESSAGES.noUninstallString, ok: false };
  }
  const reason = result.failure
    ? UNINSTALL_FAILURE_MESSAGES[result.failure](result.exitCode)
    : UNINSTALL_STATUS_MESSAGES.failed;
  return { kind: "done", text: `${UNINSTALL_STATUS_MESSAGES.failed} ${reason}`, ok: false };
}

export function ProgramsScreen() {
  const [state, setState] = useState<ProgramsState>({ kind: "loading" });
  const [query, setQuery] = useState("");

  // Estado da linha durante e depois da desinstalação.
  const [rowStatuses, setRowStatuses] = useState<Record<string, RowStatus>>({});
  // Confirmação simples no ecrã antes de desinstalar (diálogo transversal
  // chega na etapa 5).
  const [pendingUninstall, setPendingUninstall] = useState<string | null>(null);

  const [panel, setPanel] = useState<ResidualPanel | null>(null);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [confirming, setConfirming] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [report, setReport] = useState<Report | null>(null);

  useEffect(() => {
    let alive = true;
    listInstalledPrograms()
      .then((programs) => {
        if (alive) setState({ kind: "ready", programs });
      })
      .catch((error: unknown) => {
        if (alive) setState({ kind: "error", code: inventoryErrorCode(error) });
      });
    return () => {
      alive = false;
    };
  }, []);

  const programs = state.kind === "ready" ? state.programs : [];
  const visible = useMemo(() => {
    const needle = searchKey(query.trim());
    if (!needle) return programs;
    return programs.filter((program) =>
      [program.name, program.publisher, program.version]
        .filter((value): value is string => value !== null)
        .some((value) => searchKey(value).includes(needle)),
    );
  }, [programs, query]);

  function setRowStatus(key: string, status: RowStatus) {
    setRowStatuses((prev) => ({ ...prev, [key]: status }));
  }

  async function runUninstall(program: InstalledProgram) {
    const key = rowKey(program);
    const line = uninstallLine(program);
    setPendingUninstall(null);
    if (!line) return;
    setRowStatus(key, { kind: "uninstalling" });
    const result = await uninstallProgram(line);
    setRowStatus(key, uninstallResultText(result));
    if (result.status === "success") {
      // FR-03: após a desinstalação, deteta resíduos automaticamente.
      void openResiduals(program);
    }
  }

  async function openResiduals(program: InstalledProgram) {
    setSelected(new Set());
    setConfirming(false);
    setReport(null);
    setPanel({ program, phase: "detecting" });
    const items = await detectResiduals(program.name);
    // Guarda a última detecção para o Dashboard somar a categoria (FR-15).
    useResidualAnalysis.getState().record(program.name, items);
    setPanel({ program, phase: "ready", items });
  }

  function closePanel() {
    setPanel(null);
    setSelected(new Set());
    setConfirming(false);
    setReport(null);
  }

  function toggleResidual(path: string) {
    setSelected((prev) => {
      const next = new Set(prev);
      if (next.has(path)) {
        next.delete(path);
      } else {
        next.add(path);
      }
      return next;
    });
  }

  function toggleGroup(items: Residual[]) {
    setSelected((prev) => {
      const next = new Set(prev);
      const allSelected = items.every((item) => next.has(item.path));
      for (const item of items) {
        if (allSelected) {
          next.delete(item.path);
        } else {
          next.add(item.path);
        }
      }
      return next;
    });
  }

  async function confirmDelete() {
    if (!panel || panel.phase !== "ready") return;
    const chosen = panel.items.filter((item) => selected.has(item.path));
    if (chosen.length === 0) return;
    setDeleting(true);
    setConfirming(false);
    try {
      // FR-04: só o selecionado; pastas passam pelo núcleo delete existente
      // (blocklist + motivos), chaves de registo pelo comando dedicado.
      const folders = chosen
        .filter((item) => item.residualType !== "registryUninstallKey")
        .map((item) => item.path);
      const registry = chosen
        .filter((item) => item.residualType === "registryUninstallKey")
        .map((item) => item.path);
      const [folderResults, registryResults] = await Promise.all([
        folders.length > 0 ? deleteItems(folders) : Promise.resolve([]),
        registry.length > 0 ? deleteRegistryResiduals(registry) : Promise.resolve([]),
      ]);
      const results = [...folderResults, ...registryResults];
      // Regista a operação para o relatório da vista Relatório (FR-15): a
      // categoria de cada item é o tipo de resíduo de que veio.
      const categoryByPath = new Map(
        chosen.map((item) => [item.path, RESIDUAL_TYPE_LABELS[item.residualType]]),
      );
      useLastOperation.getState().record({
        finishedAt: Date.now(),
        source: RESIDUALS_CATEGORY_LABEL,
        items: results.map((result) => ({
          category:
            categoryByPath.get(result.path) ?? DELETE_DIALOG_MESSAGES.reportOtherCategory,
          path: result.path,
          freedBytes: result.freedBytes,
          status: result.status,
          detail: result.detail ?? null,
        })),
      });
      setReport({
        programName: panel.program.name,
        results,
      });
      setSelected(new Set());
    } finally {
      setDeleting(false);
    }
  }

  if (state.kind === "loading") {
    return (
      <Screen id="programas">
        <p className="panel loading" role="status" aria-live="polite">
          {PROGRAMS_MESSAGES.loading}
        </p>
      </Screen>
    );
  }

  if (state.kind === "error") {
    return (
      <Screen id="programas">
        <p className="panel error" role="alert" aria-live="assertive">
          {INVENTORY_ERROR_MESSAGES[state.code]}
        </p>
      </Screen>
    );
  }

  return (
    <Screen id="programas">
      <div className="toolbar">
        <label className="field">
          <span>{PROGRAMS_MESSAGES.searchLabel}</span>
          <input
            type="search"
            value={query}
            placeholder={PROGRAMS_MESSAGES.searchPlaceholder}
            onChange={(event) => setQuery(event.target.value)}
          />
        </label>
        <p className="count" role="status">
          {query.trim()
            ? PROGRAMS_MESSAGES.filteredSummary(visible.length, programs.length)
            : PROGRAMS_MESSAGES.summary(programs.length)}
        </p>
      </div>

      {programs.length === 0 ? (
        <p className="panel empty">{PROGRAMS_MESSAGES.empty}</p>
      ) : visible.length === 0 ? (
        <p className="panel empty">{PROGRAMS_MESSAGES.noMatches}</p>
      ) : (
        <div className="panel table-wrap">
          <table className="programs">
            <caption className="sr-only">
              {PROGRAMS_MESSAGES.tableCaption}
            </caption>
            <thead>
              <tr>
                <th scope="col">{PROGRAMS_MESSAGES.columns.name}</th>
                <th scope="col">{PROGRAMS_MESSAGES.columns.publisher}</th>
                <th scope="col">{PROGRAMS_MESSAGES.columns.version}</th>
                <th scope="col">
                  {PROGRAMS_MESSAGES.columns.installDate}
                </th>
                <th scope="col">{PROGRAMS_MESSAGES.columns.actions}</th>
              </tr>
            </thead>
            <tbody>
              {visible.map((program) => {
                const key = rowKey(program);
                const status = rowStatuses[key];
                const line = uninstallLine(program);
                const pending = pendingUninstall === key;
                return (
                  <tr key={key}>
                    <td>
                      {program.name}
                      {status?.kind === "uninstalling" && (
                        <span className="row-status" role="status" aria-live="polite">
                          {" "}
                          — {UNINSTALL_MESSAGES.uninstalling}
                        </span>
                      )}
                      {status?.kind === "done" && (
                        <span
                          className={status.ok ? "row-status ok" : "row-status fail"}
                          role="status"
                          aria-live="polite"
                        >
                          {" "}
                          — {status.text}
                        </span>
                      )}
                    </td>
                    <td className="dim">{cellValue(program.publisher)}</td>
                    <td className="dim">{cellValue(program.version)}</td>
                    <td className="dim">{formatInstallDate(program.installDate)}</td>
                    <td className="actions">
                      {pending ? (
                        <>
                          <button
                            type="button"
                            className="btn danger"
                            onClick={() => void runUninstall(program)}
                          >
                            {UNINSTALL_MESSAGES.confirmUninstallButton}
                          </button>
                          <button
                            type="button"
                            className="btn"
                            onClick={() => setPendingUninstall(null)}
                          >
                            {UNINSTALL_MESSAGES.cancelButton}
                          </button>
                        </>
                      ) : (
                        <>
                          <button
                            type="button"
                            className="btn"
                            disabled={line === null || status?.kind === "uninstalling"}
                            title={
                              line === null
                                ? UNINSTALL_STATUS_MESSAGES.noUninstallString
                                : undefined
                            }
                            onClick={() => setPendingUninstall(key)}
                          >
                            {UNINSTALL_MESSAGES.uninstallButton}
                          </button>
                          <button
                            type="button"
                            className="btn"
                            onClick={() => void openResiduals(program)}
                          >
                            {UNINSTALL_MESSAGES.findResidualsButton}
                          </button>
                        </>
                      )}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      )}

      {panel && (
        <ResidualsPanel
          panel={panel}
          selected={selected}
          confirming={confirming}
          deleting={deleting}
          report={report}
          onToggleResidual={toggleResidual}
          onToggleGroup={toggleGroup}
          onStartDelete={() => setConfirming(true)}
          onCancelDelete={() => setConfirming(false)}
          onConfirmDelete={() => void confirmDelete()}
          onClose={closePanel}
        />
      )}
    </Screen>
  );
}

type PanelProps = {
  panel: ResidualPanel;
  selected: Set<string>;
  confirming: boolean;
  deleting: boolean;
  report: Report | null;
  onToggleResidual: (path: string) => void;
  onToggleGroup: (items: Residual[]) => void;
  onStartDelete: () => void;
  onCancelDelete: () => void;
  onConfirmDelete: () => void;
  onClose: () => void;
};

/** Resíduos agrupados por tipo, com pré-visualização obrigatória (D-04),
 * seleção explícita e confirmação simples no ecrã (etapa 4). */
function ResidualsPanel({
  panel,
  selected,
  confirming,
  deleting,
  report,
  onToggleResidual,
  onToggleGroup,
  onStartDelete,
  onCancelDelete,
  onConfirmDelete,
  onClose,
}: PanelProps) {
  const items = panel.phase === "ready" ? panel.items : [];
  const groups = useMemo(() => {
    const byType = new Map<ResidualType, Residual[]>();
    for (const item of items) {
      const group = byType.get(item.residualType);
      if (group) {
        group.push(item);
      } else {
        byType.set(item.residualType, [item]);
      }
    }
    return [...byType.entries()];
  }, [items]);

  const chosen = items.filter((item) => selected.has(item.path));
  const chosenBytes = chosen.reduce((total, item) => total + item.sizeBytes, 0);

  return (
    <section className="panel residuals" aria-label={UNINSTALL_MESSAGES.residualsFor(panel.program.name)}>
      <h3>{UNINSTALL_MESSAGES.residualsFor(panel.program.name)}</h3>

      {panel.phase === "detecting" && (
        <p role="status" aria-live="polite" className="dim">
          {UNINSTALL_MESSAGES.detectingResiduals}
        </p>
      )}

      {panel.phase === "ready" && items.length === 0 && (
        <p className="dim">{UNINSTALL_MESSAGES.noResiduals}</p>
      )}

      {panel.phase === "ready" &&
        items.length > 0 &&
        groups.map(([type, groupItems]) => {
          const allSelected = groupItems.every((item) => selected.has(item.path));
          return (
            <fieldset key={type} className="residual-group">
              <legend>
                <label>
                  <input
                    type="checkbox"
                    checked={allSelected}
                    onChange={() => onToggleGroup(groupItems)}
                    aria-label={`${RESIDUAL_TYPE_LABELS[type]} — selecionar todos`}
                  />{" "}
                  {RESIDUAL_TYPE_LABELS[type]}
                </label>
              </legend>
              <ul>
                {groupItems.map((item) => (
                  <li key={item.path}>
                    <label>
                      <input
                        type="checkbox"
                        checked={selected.has(item.path)}
                        onChange={() => onToggleResidual(item.path)}
                      />{" "}
                      <span className="path">{item.path}</span>
                      {item.sizeBytes > 0 && (
                        <span className="dim"> · {formatSize(item.sizeBytes)}</span>
                      )}
                    </label>
                  </li>
                ))}
              </ul>
            </fieldset>
          );
        })}

      {panel.phase === "ready" && items.length > 0 && (
        <div className="residual-actions">
          {/* Pré-visualização obrigatória (D-04): itens + espaço antes de apagar. */}
          <p className="preview" role="status" aria-live="polite">
            {UNINSTALL_MESSAGES.previewTotal(chosen.length, formatSize(chosenBytes))}
          </p>
          <div className="buttons">
            <button
              type="button"
              className="btn danger"
              disabled={chosen.length === 0 || deleting}
              onClick={onStartDelete}
            >
              {UNINSTALL_MESSAGES.deleteSelectedButton}
            </button>
            <button type="button" className="btn" onClick={onClose} disabled={deleting}>
              {UNINSTALL_MESSAGES.closePanelButton}
            </button>
          </div>
        </div>
      )}

      {confirming && (
        <div className="confirm" role="alertdialog" aria-label={UNINSTALL_MESSAGES.confirmTitle}>
          <p role="alert">
            <strong>{UNINSTALL_MESSAGES.confirmTitle}. </strong>
            {UNINSTALL_MESSAGES.confirmBody(chosen.length, formatSize(chosenBytes))}
          </p>
          <div className="buttons">
            <button type="button" className="btn danger" onClick={onConfirmDelete}>
              {UNINSTALL_MESSAGES.confirmDeleteButton}
            </button>
            <button type="button" className="btn" onClick={onCancelDelete}>
              {UNINSTALL_MESSAGES.cancelButton}
            </button>
          </div>
        </div>
      )}

      {deleting && (
        <p role="status" aria-live="polite" className="dim">
          {UNINSTALL_MESSAGES.deleting}
        </p>
      )}

      {report && (
        <div className="report" aria-label={UNINSTALL_MESSAGES.reportTitle}>
          <h4>{UNINSTALL_MESSAGES.reportTitle}</h4>
          <p role="status" aria-live="polite">
            {UNINSTALL_MESSAGES.reportSummary(
              report.results.filter((result) => result.status === "deleted").length,
              report.results.filter((result) => result.status !== "deleted").length,
            )}
          </p>
          <ul>
            {report.results.map((result) => (
              <li key={result.path}>
                <span className="path">{result.path}</span>
                <span
                  className={result.status === "deleted" ? "ok" : "fail"}
                >
                  {" "}
                  — {DELETE_STATUS_MESSAGES[result.status]}
                </span>
              </li>
            ))}
          </ul>
        </div>
      )}
    </section>
  );
}