import { ItemPages } from "./ItemPages";
import { isDemo, type DeleteMode } from "../api";
import { useWorkspace } from "../state/workspace";
import { useEffect, useMemo, useRef, useState } from "react";
import {
  isDeletablePlanItem,
  needsPermanentMode,
  useDeletionPlan,
  type PlanItem,
} from "../state/cleanup";
import {
  DELETE_DIALOG_MESSAGES,
  DELETE_STATUS_MESSAGES,
  DEV_NOT_REMOVABLE_MESSAGES,
  RESTORE_POINT_MESSAGES,
} from "../i18n/messages";
import { useSettings } from "../state/settings";
import { getRestorePointStatus, type RestorePointStatusReport } from "../api";
import { isCompletedStatus, resultReasonText } from "../lib/report";
import { formatSize } from "../lib/format";

const MODE_OPTIONS: { value: DeleteMode; label: string }[] = [
  { value: "recycle", label: DELETE_DIALOG_MESSAGES.modes.recycle },
  { value: "simulate", label: DELETE_DIALOG_MESSAGES.modes.simulate },
  { value: "permanent", label: DELETE_DIALOG_MESSAGES.modes.permanent },
];

/**
 * Diálogo de confirmação transversal (P-04, M0.1/M0.2): instância única
 * montada no App. Modo predefinido Reciclagem; Permanente exige checkbox
 * extra; Simular valida e mede sem mutar nada. Fase confirming → deleting → done.
 */
export function DeleteDialog() {
  const {
    dialogOpen,
    contextTitle,
    phase,
    mode,
    permanentConfirmed,
    progress,
    results,
    restorePoint,
    closeDialog,
    setMode,
    setPermanentConfirmed,
    confirm,
  } = useDeletionPlan();

  const dialogRef = useRef<HTMLDivElement>(null);
  const cancelButtonRef = useRef<HTMLButtonElement>(null);
  const previouslyFocused = useRef<HTMLElement | null>(null);

  useEffect(() => {
    if (!dialogOpen) return;
    previouslyFocused.current = document.activeElement as HTMLElement | null;
    cancelButtonRef.current?.focus();
    return () => previouslyFocused.current?.focus();
  }, [dialogOpen]);

  useEffect(() => {
    if (!dialogOpen) return;
    function onKeyDown(event: KeyboardEvent) {
      if (event.key === "Escape" && phase === "confirming") closeDialog();
    }
    document.addEventListener("keydown", onKeyDown);
    return () => document.removeEventListener("keydown", onKeyDown);
  }, [dialogOpen, phase, closeDialog]);

  useEffect(() => {
    if (!dialogOpen) return;
    function onTab(event: KeyboardEvent) {
      const dialog = dialogRef.current;
      if (!dialog || event.key !== "Tab") return;
      const focusable = Array.from(
        dialog.querySelectorAll<HTMLElement>(
          'button:not(:disabled), input:not(:disabled), [tabindex]:not([tabindex="-1"])',
        ),
      );
      if (focusable.length === 0) return;
      const first = focusable[0];
      const last = focusable[focusable.length - 1];
      const active = document.activeElement;
      if (event.shiftKey && (active === first || !dialog.contains(active))) {
        event.preventDefault();
        last.focus();
      } else if (
        !event.shiftKey &&
        (active === last || !dialog.contains(active))
      ) {
        event.preventDefault();
        first.focus();
      }
    }
    document.addEventListener("keydown", onTab);
    return () => document.removeEventListener("keydown", onTab);
  }, [dialogOpen]);

  const candidates = useDeletionPlan((state) => state.candidates);
  const checked = useDeletionPlan((state) => state.checked);
  const checkedItems = useMemo(
    () =>
      candidates.filter(
        (item) => checked.has(item.path) && isDeletablePlanItem(item),
      ),
    [candidates, checked],
  );
  const checkedBytes = useMemo(
    () => checkedItems.reduce((total, item) => total + item.sizeBytes, 0),
    [checkedItems],
  );

  const groups = useMemo(
    () => groupByCategory(candidates.filter(isDeletablePlanItem)),
    [candidates],
  );
  const nonDeletable = useMemo(
    () => candidates.filter((item) => !isDeletablePlanItem(item)),
    [candidates],
  );

  useEffect(() => {
    if (dialogOpen && phase === "done" && mode !== "simulate") void useWorkspace.getState().capacity();
  }, [dialogOpen, phase, mode]);
  if (!dialogOpen) return null;

  const deletedCount =
    results?.filter((r) => r.status === "deleted").length ?? 0;
  const recycledCount =
    results?.filter((r) => r.status === "recycled").length ?? 0;
  const simulatedCount =
    results?.filter((r) => r.status === "simulated").length ?? 0;
  const freedBytes =
    results?.reduce((total, r) => total + r.freedBytes, 0) ?? 0;
  const recycledBytes =
    results
      ?.filter((r) => r.status === "recycled")
      .reduce((total, r) => total + r.sizeBytes, 0) ?? 0;
  const simulatedBytes =
    results
      ?.filter((r) => r.status === "simulated")
      .reduce((total, r) => total + r.sizeBytes, 0) ?? 0;
  const failed = (results?.length ?? 0) - deletedCount - recycledCount - simulatedCount;
  const failedResults = results?.filter((r) => !isCompletedStatus(r.status)) ?? [];
  const explainedResults =
    results?.filter((r) => r.reason && isCompletedStatus(r.status)) ?? [];
  const uacDeclined =
    results?.some((r) => r.reason === "elevationUacDeclined") ?? false;
  const hasAdminSelected = checkedItems.some((item) => item.requiresAdmin);
  const blockedBin = mode === "recycle" && checkedItems.some(needsPermanentMode);
  const hasRegistrySelected = checkedItems.some((item) => item.registry);

  const summarySuffix =
    mode === "simulate"
      ? DELETE_DIALOG_MESSAGES.simulateSummarySuffix
      : mode === "permanent"
        ? DELETE_DIALOG_MESSAGES.permanentSummarySuffix
        : DELETE_DIALOG_MESSAGES.recycleSummarySuffix;

  const confirmLabel =
    mode === "simulate"
      ? DELETE_DIALOG_MESSAGES.simulateButton(checkedItems.length)
      : mode === "recycle"
        ? DELETE_DIALOG_MESSAGES.recycleButton(checkedItems.length)
        : DELETE_DIALOG_MESSAGES.confirmButton(checkedItems.length);

  return (
    <div
      className="dialog-backdrop"
      onClick={() => phase === "confirming" && closeDialog()}
    >
      <div
        ref={dialogRef}
        className="dialog"
        role="alertdialog"
        aria-modal="true"
        aria-label={contextTitle || DELETE_DIALOG_MESSAGES.defaultTitle}
        onClick={(event) => event.stopPropagation()}
      >
        {phase === "confirming" && (
          <>
            <h3>{contextTitle || DELETE_DIALOG_MESSAGES.defaultTitle}</h3>

            <fieldset className="dialog-group dialog-mode">
              <legend>{DELETE_DIALOG_MESSAGES.modeLabel}</legend>
              <div className="mode-options">
                {MODE_OPTIONS.map((option) => (
                  <label key={option.value} className="mode-option">
                    <input
                      type="radio"
                      name="delete-mode"
                      value={option.value}
                      checked={mode === option.value}
                      onChange={() => setMode(option.value)}
                    />{" "}
                    <strong>{option.label}</strong>
                  </label>
                ))}
              </div>
            </fieldset>

            <p className="dialog-summary" role="status" aria-live="polite">
              {DELETE_DIALOG_MESSAGES.summary(
                checkedItems.length,
                formatSize(checkedBytes),
              )}{" "}
              {summarySuffix}
            </p>

            {isDemo && <p className="dim">{DELETE_DIALOG_MESSAGES.demoNotice}</p>}

            {blockedBin && <p role="alert" className="fail">{DELETE_DIALOG_MESSAGES.binModeNotice}</p>}
            {!isDemo && !blockedBin && mode === "recycle" && (
              <p className="dim">{DELETE_DIALOG_MESSAGES.recycleNotice}</p>
            )}
            {!isDemo && mode === "simulate" && (
              <p className="dim">{DELETE_DIALOG_MESSAGES.simulateNote}</p>
            )}
            {hasRegistrySelected && (
              <p className="dim">
                {mode === "recycle"
                  ? DELETE_DIALOG_MESSAGES.registryRecycleNote
                  : DELETE_DIALOG_MESSAGES.registryBackupNote}
              </p>
            )}
            {hasAdminSelected && mode !== "simulate" && (
              <p className="admin-note" role="status">
                {DELETE_DIALOG_MESSAGES.adminNote(
                  checkedItems.filter((item) => item.requiresAdmin).length,
                )}
              </p>
            )}

            {mode === "permanent" && (
              <p className="fail">
                <label>
                  <input
                    type="checkbox"
                    checked={permanentConfirmed}
                    onChange={(e) => setPermanentConfirmed(e.target.checked)}
                  />{" "}
                  {DELETE_DIALOG_MESSAGES.permanentConfirmLabel}
                </label>
              </p>
            )}

            {groups.map(([label, items]) => (
              <CategoryGroup key={label} label={label} items={items} />
            ))}

            {nonDeletable.length > 0 && (
              <section className="dialog-nondeletable">
                <h4>{DELETE_DIALOG_MESSAGES.nonDeletableTitle}</h4>
                <ItemPages items={nonDeletable}>
                  {(rows) => (
                    <ul>
                      {rows.map((item) => (
                        <li key={item.path}>
                          <span className="path">{item.path}</span>
                          <span className="dim"> — {nonDeletableReason(item)}</span>
                        </li>
                      ))}
                    </ul>
                  )}
                </ItemPages>
              </section>
            )}

            <RestorePointNotice mode={mode} checkedItems={checkedItems} />
            <div className="dialog-buttons">
              <button
                ref={cancelButtonRef}
                type="button"
                className="btn"
                onClick={closeDialog}
              >
                {DELETE_DIALOG_MESSAGES.cancelButton}
              </button>
              <button
                type="button"
                className={mode === "permanent" ? "btn danger" : "btn primary"}
                disabled={
                  checkedItems.length === 0 || blockedBin ||
                  (mode === "permanent" && !permanentConfirmed)
                }
                onClick={() => void confirm()}
              >
                {confirmLabel}
              </button>
            </div>
          </>
        )}

        {phase === "deleting" && progress && (
          <p role="status" aria-live="assertive" className="dialog-progress">
            {DELETE_DIALOG_MESSAGES.deleting} —{" "}
            {DELETE_DIALOG_MESSAGES.progressLabel(
              progress.done,
              progress.total,
            )}
          </p>
        )}

        {phase === "done" && results && (
          <>
            <h3>{DELETE_DIALOG_MESSAGES.reportTitle}</h3>
            <p className="dialog-summary" role="status" aria-live="assertive">
              {DELETE_DIALOG_MESSAGES.reportFreed(formatSize(freedBytes))}
            </p>
            {recycledCount > 0 && (
              <>
                <p className="ok">
                  {DELETE_DIALOG_MESSAGES.recycledBytesLabel(
                    formatSize(recycledBytes),
                  )}
                </p>
                <p className="dim">{DELETE_DIALOG_MESSAGES.recycledSpaceNote}</p>
              </>
            )}
            {simulatedCount > 0 && (
              <>
                <p className="dim">
                  {DELETE_DIALOG_MESSAGES.simulatedBytesLabel(
                    formatSize(simulatedBytes),
                  )}
                </p>
                <p className="dim">{DELETE_DIALOG_MESSAGES.simulatedSpaceNote}</p>
              </>
            )}
            {uacDeclined && (
              <p className="fail" role="alert">
                {DELETE_DIALOG_MESSAGES.uacDeclinedBanner}
              </p>
            )}
            {restorePoint && (
              <p
                className={restorePoint === "created" ? "ok" : "dim"}
                role="status"
              >
                <strong>{DELETE_DIALOG_MESSAGES.restorePointTitle}: </strong>
                {restorePointStatusLabel(restorePoint)}
              </p>
            )}
            <p>
              {DELETE_DIALOG_MESSAGES.reportSummaryMixed(
                deletedCount,
                recycledCount,
                simulatedCount,
                failed,
              )}
            </p>
            {explainedResults.length > 0 && (
              <section className="dialog-reasons">
                <h4>{DELETE_DIALOG_MESSAGES.itemReasonsTitle}</h4>
                <ItemPages items={explainedResults}>
                  {(rows) => (
                    <ul>
                      {rows.map((result) => (
                        <li key={result.path}>
                          <span className="path">{result.path}</span>
                          <span className="dim">
                            {" "}
                            — {resultReasonText(result)}
                          </span>
                        </li>
                      ))}
                    </ul>
                  )}
                </ItemPages>
              </section>
            )}
            {failed > 0 && (
              <section className="dialog-nondeletable">
                <h4>{DELETE_DIALOG_MESSAGES.reportFailedTitle}</h4>
                <ItemPages items={failedResults}>
                  {(rows) => (
                    <ul>
                      {rows.map((result) => (
                        <li key={result.path}>
                          <span className="path">{result.path}</span>
                          <span className="fail">
                            {" "}
                            —{" "}
                            {resultReasonText(result) ??
                              DELETE_STATUS_MESSAGES[result.status]}
                          </span>
                        </li>
                      ))}
                    </ul>
                  )}
                </ItemPages>
              </section>
            )}
            <div className="dialog-buttons">
              <button type="button" className="btn" onClick={closeDialog}>
                {DELETE_DIALOG_MESSAGES.closeButton}
              </button>
            </div>
          </>
        )}
      </div>
    </div>
  );
}

function nonDeletableReason(item: PlanItem): string {
  if (item.excluded) {
    return DELETE_DIALOG_MESSAGES.excludedReason;
  }
  if (item.removal?.code === "notRemovable") {
    return DEV_NOT_REMOVABLE_MESSAGES[item.removal.reason];
  }
  return DELETE_DIALOG_MESSAGES.protectedReason;
}

function groupByCategory(items: PlanItem[]): [string, PlanItem[]][] {
  const groups = new Map<string, PlanItem[]>();
  for (const item of items) {
    const group = groups.get(item.categoryLabel);
    if (group) {
      group.push(item);
    } else {
      groups.set(item.categoryLabel, [item]);
    }
  }
  return [...groups.entries()];
}

function CategoryGroup({ label, items }: { label: string; items: PlanItem[] }) {
  const setCategoryChecked = useDeletionPlan(
    (state) => state.setCategoryChecked,
  );
  const allChecked = useDeletionPlan((state) =>
    items.every((item) => state.checked.has(item.path)),
  );

  return (
    <fieldset className="dialog-group">
      <legend>
        <label>
          <input
            type="checkbox"
            checked={allChecked}
            onChange={() =>
              setCategoryChecked(items[0].categoryId, !allChecked)
            }
          />{" "}
          {label}
        </label>
      </legend>
      <ItemPages items={items}>
        {(rows) => (
          <ul>
            {rows.map((item) => (
              <ItemRow key={item.path} item={item} />
            ))}
          </ul>
        )}
      </ItemPages>
    </fieldset>
  );
}

function ItemRow({ item }: { item: PlanItem }) {
  const toggleItem = useDeletionPlan((state) => state.toggleItem);
  const checked = useDeletionPlan((state) => state.checked.has(item.path));
  return (
    <li>
      <label>
        <input
          type="checkbox"
          checked={checked}
          onChange={() => toggleItem(item.path)}
        />{" "}
        <span className="path">{item.path}</span>
        <span className="dim"> · {formatSize(item.sizeBytes)}</span>
      </label>
      {item.requiresAdmin && (
        <small className="dim admin-badge">
          {" "}
          · {DELETE_DIALOG_MESSAGES.adminBadge}
        </small>
      )}
    </li>
  );
}

function restorePointStatusLabel(status: import("../api").RestorePointStatus): string {
  if (status === "created") return RESTORE_POINT_MESSAGES.status.created;
  if (status === "protectionDisabled") return RESTORE_POINT_MESSAGES.status.protectionDisabled;
  if (status === "adminRequired") return RESTORE_POINT_MESSAGES.status.adminRequired;
  if (status === "skipped") return RESTORE_POINT_MESSAGES.status.skipped;
  if (typeof status === "object" && status && "failed" in status) {
    const f = status.failed;
    return RESTORE_POINT_MESSAGES.status[f] ?? RESTORE_POINT_MESSAGES.status.checkpointFailed;
  }
  return RESTORE_POINT_MESSAGES.status.checkpointFailed;
}

function RestorePointNotice({
  mode,
  checkedItems,
}: {
  mode: DeleteMode;
  checkedItems: PlanItem[];
}) {
  const settings = useSettings((s) => s.settings);
  const [rpStatus, setRpStatus] = useState<RestorePointStatusReport | null>(null);
  useEffect(() => {
    if (!settings.restorePoints) return;
    void getRestorePointStatus().then(setRpStatus).catch(() => setRpStatus(null));
  }, [settings.restorePoints]);

  const totalBytes = checkedItems.reduce((sum, item) => sum + (item.sizeBytes || 0), 0);
  const isLarge =
    checkedItems.length > (settings.restoreMinItems ?? 50) ||
    totalBytes > (settings.restoreMinBytes ?? 1024 * 1024 * 1024);
  const hasAdminSelected = checkedItems.some((item) => item.requiresAdmin);

  if (!isLarge) return null;
  if (!settings.restorePoints) {
    return <p className="dim">{RESTORE_POINT_MESSAGES.optInHelp}</p>;
  }
  return (
    <div className="dim" role="status" aria-live="polite">
      <p>{RESTORE_POINT_MESSAGES.thresholds(settings.restoreMinItems, Math.round((settings.restoreMinBytes / (1024 ** 3)) * 10) / 10)}</p>
      {mode === "simulate" ? (
        <p>{RESTORE_POINT_MESSAGES.skippedSimulate}</p>
      ) : hasAdminSelected ? (
        <p>{RESTORE_POINT_MESSAGES.willCreate} {RESTORE_POINT_MESSAGES.adminNote}</p>
      ) : (
        <p>{RESTORE_POINT_MESSAGES.willCreate}</p>
      )}
      {rpStatus?.protection === "disabled" && (
        <p className="fail">{RESTORE_POINT_MESSAGES.protectionDisabled}</p>
      )}
      {rpStatus?.protection === "unknown" && (
        <p>{RESTORE_POINT_MESSAGES.protectionUnknown}</p>
      )}
    </div>
  );
}
