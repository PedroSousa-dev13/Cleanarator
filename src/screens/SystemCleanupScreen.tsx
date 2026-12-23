import { useEffect, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Screen } from "../components/Screen";
import { useSystemCleanAnalysis, useDeletionPlan } from "../state/cleanup";
import {
  SYSTEM_CLEAN_CATEGORY_HINTS,
  SYSTEM_CLEAN_CATEGORY_LABELS,
  SYSTEM_CLEAN_MESSAGES,
  SCAN_ERROR_MESSAGES,
} from "../i18n/messages";
import { formatSize } from "../lib/format";
import type { CategoryReport } from "../api";

const CONTEXT_TITLE = "Limpeza do Sistema";

/** Vista Limpeza do Sistema (FR-05/06/07): análise só-leitura por categoria,
 * seleção e pré-visualização obrigatória no diálogo transversal (P-04).
 * A vista nunca apaga: só mede e envia a lista confirmada pelo diálogo. */
export function SystemCleanupScreen() {
  const [storageError, setStorageError] = useState(false);
  const { status, reports, analyze } = useSystemCleanAnalysis();
  const { candidates, checked, dialogOpen, phase, setCandidates, openDialog } =
    useDeletionPlan();

  // Depois de uma operação concluída e do diálogo fechado, re-analisa para
  // os cartões refletirem o estado real do disco.
  useEffect(() => {
    if (phase === "done" && !dialogOpen) void analyze();
  }, [phase, dialogOpen, analyze]);

  // Cada análise nova repõe o plano: seleção antiga não sobrevive.
  useEffect(() => {
    if (status !== "done") return;
    setCandidates(
      reports.flatMap((report) =>
        report.items.map((item) => ({
          ...item,
          categoryId: report.id,
          categoryLabel: SYSTEM_CLEAN_CATEGORY_LABELS[report.id],
        })),
      ),
    );
  }, [status, reports, setCandidates]);

  function runAnalysis() {
    useDeletionPlan.getState().closeDialog();
    void analyze();
  }

  const hasResults = status === "done" && reports.length > 0;
  const incompleteScan = reports.some((report) => report.error !== null);
  const allLocationsScanned = reports.every((report) => report.locations.length > 0);
  const emptyScan = hasResults && !incompleteScan && allLocationsScanned &&
    reports.every((report) => report.items.length === 0);

  const checkedCount = candidates.filter(
    (item) => !item.protected && checked.has(item.path),
  ).length;
  const checkedBytes = candidates
    .filter((item) => !item.protected && checked.has(item.path))
    .reduce((total, item) => total + item.sizeBytes, 0);

  return (
    <Screen id="sistema">
      <div className="clean-toolbar">
        <button
          type="button"
          className="btn"
          disabled={status === "analyzing" || dialogOpen}
          onClick={runAnalysis}
        >
          {status === "analyzing"
            ? SYSTEM_CLEAN_MESSAGES.analyzing
            : status === "done"
              ? SYSTEM_CLEAN_MESSAGES.reanalyzeButton
              : SYSTEM_CLEAN_MESSAGES.analyzeButton}
        </button>
        {status === "analyzing" && (
          <p role="status" aria-live="polite" className="dim">
            {SYSTEM_CLEAN_MESSAGES.analyzing}
          </p>
        )}
        {status === "error" && (
          <p role="alert" className="fail">
            {SYSTEM_CLEAN_MESSAGES.loadError}
          </p>
        )}
      </div>

      <section className="panel scan-notice" aria-labelledby="windows-storage-title">
        <h3 id="windows-storage-title">Limpeza gerida pelo Windows</h3>
        <p>Revê os ficheiros temporários do sistema e as opções de limpeza de atualizações em Armazenamento. O Windows apresenta as categorias disponíveis e pede confirmação antes da remoção.</p>
        <button type="button" className="btn" onClick={async () => {
          setStorageError(false);
          try {
            await openUrl("ms-settings:storagesense");
          } catch {
            setStorageError(true);
          }
        }}>Abrir Armazenamento do Windows</button>
        {storageError && <p role="alert">Abre Definições → Sistema → Armazenamento → Ficheiros temporários.</p>}
      </section>

      {status === "idle" && (
        <p className="panel empty">
          <strong>{SYSTEM_CLEAN_MESSAGES.notAnalyzedTitle}. </strong>
          {SYSTEM_CLEAN_MESSAGES.notAnalyzedBody}
        </p>
      )}

      {emptyScan && (
        <p className="panel empty">
          <strong>{SYSTEM_CLEAN_MESSAGES.emptyStateTitle}. </strong>
          {SYSTEM_CLEAN_MESSAGES.emptyStateBody}
        </p>
      )}

      {hasResults && (
        <>
          {incompleteScan && (
            <p className="panel scan-notice" role="status">
              A análise ficou incompleta. Podes rever os resultados das localizações analisadas.
            </p>
          )}
          <div className="clean-cards">
            {reports.map((report) => (
              <CategoryCard key={report.id} report={report} />
            ))}
          </div>

          <div className="clean-selection">
            <p role="status" aria-live="polite">
              {SYSTEM_CLEAN_MESSAGES.selectionSummary(checkedCount, formatSize(checkedBytes))}
            </p>
            <button
              type="button"
              className="btn primary"
              disabled={checkedCount === 0 || dialogOpen}
              onClick={() => openDialog(CONTEXT_TITLE)}
            >
              {SYSTEM_CLEAN_MESSAGES.previewButton}
            </button>
          </div>
        </>
      )}
    </Screen>
  );
}

function CategoryCard({ report }: { report: CategoryReport }) {
  const { setCategoryChecked, candidates, checked } = useDeletionPlan();
  const label = SYSTEM_CLEAN_CATEGORY_LABELS[report.id];
  const deletable = report.items.filter((item) => !item.protected);
  const protectedCount = report.items.length - deletable.length;
  const selectableBytes = deletable.reduce((total, item) => total + item.sizeBytes, 0);
  const allChecked =
    deletable.length > 0 && deletable.every((item) => checked.has(item.path));
  const inPlan = candidates.some((item) => item.categoryId === report.id);

  return (
    <section className="panel clean-card">
      <header>
        <h3>{label}</h3>
        <p className="dim">{SYSTEM_CLEAN_CATEGORY_HINTS[report.id]}</p>
      </header>

      {report.error ? (
        <p role="status" className="dim">
          {SYSTEM_CLEAN_MESSAGES.categoryError}{" "}
          {SCAN_ERROR_MESSAGES[report.error.code]}
        </p>
      ) : report.locations.length === 0 ? (
        <p className="dim">Nenhuma localização analisada.</p>
      ) : null}
      {report.locations.length > 0 && (
        <>
          <p>
            {SYSTEM_CLEAN_MESSAGES.filesSummary(report.fileCount, formatSize(report.totalBytes))}
          </p>
          <p><strong>{formatSize(selectableBytes)}</strong> em itens selecionáveis</p>
          <details className="clean-locations">
            <summary>{SYSTEM_CLEAN_MESSAGES.locationsLabel} ({report.locations.length})</summary>
            <ul>{report.locations.map((location) => <li key={location}>{location}</li>)}</ul>
          </details>
          {protectedCount > 0 && (
            <p className="dim">
              {protectedCount}{" "}
              {protectedCount === 1
                ? SYSTEM_CLEAN_MESSAGES.protectedItem
                : `${SYSTEM_CLEAN_MESSAGES.protectedItem}s`}
            </p>
          )}
          {deletable.length > 0 && inPlan && (
            <label className="clean-select">
              <input
                type="checkbox"
                checked={allChecked}
                onChange={() => setCategoryChecked(report.id, !allChecked)}
                aria-label={SYSTEM_CLEAN_MESSAGES.selectCategory(label)}
              />{" "}
              {SYSTEM_CLEAN_MESSAGES.selectAll}
            </label>
          )}
        </>
      )}
    </section>
  );
}
