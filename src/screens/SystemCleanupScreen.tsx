import { ItemPages } from "../components/ItemPages";
import { isDemo } from "../api";
import { useCurrentView } from "../state/useCurrentView";
import { useEffect, useState, useMemo } from "react";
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

export function SystemCleanupScreen() {
  const [storageError, setStorageError] = useState(false);
  const section = useCurrentView((s) => s.section);
  const { status, reports: all, analyze } = useSystemCleanAnalysis();
  const reports = useMemo(
    () =>
      all.filter(
        (r) =>
          section === "all" ||
          r.id === section ||
          (section === "windows" &&
            (r.id === "systemTemp" || r.id === "windowsUpdateTemp")),
      ),
    [all, section],
  );
  const candidates = useDeletionPlan((s) => s.candidates);
  const checked = useDeletionPlan((s) => s.checked);
  const dialogOpen = useDeletionPlan((s) => s.dialogOpen);
  const setCandidates = useDeletionPlan((s) => s.setCandidates);
  const openDialog = useDeletionPlan((s) => s.openDialog);

  useEffect(
    () =>
      useDeletionPlan.subscribe((current, previous) => {
        if (
          previous.dialogOpen &&
          previous.phase === "done" &&
          previous.mode !== "simulate" &&
          !current.dialogOpen
        )
          void analyze();
      }),
    [analyze],
  );

  useEffect(() => {
    if (status !== "done") return;
    setCandidates(
      reports.flatMap((report) =>
        report.items.map((item) => ({
          ...item,
          categoryId: report.id,
          categoryLabel: SYSTEM_CLEAN_CATEGORY_LABELS[report.id],
          requiresAdmin: item.requiresAdmin || report.requiresAdmin,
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
  const allLocationsScanned = reports.every(
    (report) => report.locations.length > 0,
  );
  const emptyScan =
    hasResults &&
    !incompleteScan &&
    allLocationsScanned &&
    reports.every((report) => report.items.length === 0);

  const checkedCount = candidates.filter(
    (item) => !item.protected && !item.excluded && checked.has(item.path),
  ).length;
  const checkedBytes = candidates
    .filter((item) => !item.protected && !item.excluded && checked.has(item.path))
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
              {SYSTEM_CLEAN_MESSAGES.incompleteScanNotice}
            </p>
          )}
          <div className="panel categories">
            {reports.map((report) => (
              <CategoryCard key={report.id} report={report} />
            ))}
          </div>

          {section !== "windows" && (
            <div className="clean-selection">
              <p role="status" aria-live="polite">
                {SYSTEM_CLEAN_MESSAGES.selectionSummary(
                  checkedCount,
                  formatSize(checkedBytes),
                )}
              </p>
              <button
                type="button"
                className="btn primary"
                disabled={checkedCount === 0 || dialogOpen}
                onClick={() =>
                  openDialog(SYSTEM_CLEAN_MESSAGES.contextTitle)
                }
              >
                {SYSTEM_CLEAN_MESSAGES.previewButton}
              </button>
            </div>
          )}
        </>
      )}
      {(section === "all" || section === "windows") && (
        <div className="panel windows">
          <h3>{SYSTEM_CLEAN_MESSAGES.windowsStorageTitle}</h3>
          <p className="dim">{SYSTEM_CLEAN_MESSAGES.windowsStorageBody}</p>
          {isDemo || storageError ? (
            <p>{SYSTEM_CLEAN_MESSAGES.windowsStorageDemoPath}</p>
          ) : (
            <button
              className="text"
              onClick={() =>
                openUrl("ms-settings:storagesense").catch(() =>
                  setStorageError(true),
                )
              }
            >
              {SYSTEM_CLEAN_MESSAGES.windowsStorageOpenButton}
            </button>
          )}
        </div>
      )}
    </Screen>
  );
}

function CategoryCard({ report }: { report: CategoryReport }) {
  const setCategoryChecked = useDeletionPlan((s) => s.setCategoryChecked);
  const candidates = useDeletionPlan((s) => s.candidates);
  const checked = useDeletionPlan((s) => s.checked);
  const label = SYSTEM_CLEAN_CATEGORY_LABELS[report.id];
  const deletable = report.items.filter((item) => !item.protected && !item.excluded);
  const protectedCount = report.items.filter((item) => item.protected).length;
  const selected = deletable.filter((item) => checked.has(item.path));
  const all = deletable.length > 0 && selected.length === deletable.length;
  const toggle = useDeletionPlan((s) => s.toggleItem);
  const sizeSubLabel = report.requiresAdmin
    ? SYSTEM_CLEAN_MESSAGES.adminBadge
    : report.id === "recycleBin"
      ? SYSTEM_CLEAN_MESSAGES.irreversibleBadge
      : SYSTEM_CLEAN_MESSAGES.filesCount(report.fileCount);

  return (
    <div className="category">
      <input
        type="checkbox"
        aria-label={label}
        ref={(node) => {
          if (node) node.indeterminate = !all && selected.length > 0;
        }}
        checked={all}
        disabled={!deletable.length || !candidates.length}
        onChange={() => setCategoryChecked(report.id, !all)}
      />
      <details>
        <summary>
          <span>
            {label}
            <small>{SYSTEM_CLEAN_CATEGORY_HINTS[report.id]}</small>
          </span>
          <span className={report.requiresAdmin ? "dim" : "ok"}>
            {formatSize(report.totalBytes)}
            <small>{sizeSubLabel}</small>
          </span>
        </summary>
        {report.error && (
          <p className="fail">{SCAN_ERROR_MESSAGES[report.error.code]}</p>
        )}
        {report.requiresAdmin && (
          <p className="dim">{SYSTEM_CLEAN_MESSAGES.adminCategoryHint}</p>
        )}
        {!report.items.length && (
          <p className="dim">{SYSTEM_CLEAN_MESSAGES.noItems}</p>
        )}
        {!!protectedCount && (
          <p className="dim">
            {SYSTEM_CLEAN_MESSAGES.protectedCountNote(protectedCount)}
          </p>
        )}
        {report.locations.map((path) => (
          <p className="path dim" key={path}>
            {path}
          </p>
        ))}
        <ItemPages items={report.items}>
          {(rows) => (
            <div className="file-list">
              {rows.map((item) => (
                <label key={item.path}>
                  <input
                    type="checkbox"
                    disabled={item.protected || Boolean(item.excluded)}
                    checked={!item.excluded && checked.has(item.path)}
                    onChange={() => toggle(item.path)}
                  />
                  <span className="path">{item.path}</span>
                  <small>
                    {item.excluded
                      ? SYSTEM_CLEAN_MESSAGES.excludedBadge
                      : formatSize(item.sizeBytes)}
                  </small>
                </label>
              ))}
            </div>
          )}
        </ItemPages>
      </details>
    </div>
  );
}
