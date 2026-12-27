import { isDemo } from "../api";
import { useWorkspace } from "../state/workspace";
import { useEffect, useMemo, useRef } from "react";
import {
  isDeletablePlanItem,
  useDeletionPlan,
  type PlanItem,
} from "../state/cleanup";
import {
  DELETE_DIALOG_MESSAGES,
  DELETE_STATUS_MESSAGES,
  DEV_NOT_REMOVABLE_MESSAGES,
} from "../i18n/messages";
import { formatSize } from "../lib/format";

/**
 * Diálogo de confirmação transversal (P-04): instância única montada no App,
 * aberta de qualquer vista de limpeza. Fase confirming → deleting → done.
 * É o único caminho da app até ao `delete_items` com lista do utilizador —
 * a UI nunca apaga fora daqui (D-04).
 */
export function DeleteDialog() {
  const {
    dialogOpen,
    contextTitle,
    phase,
    progress,
    results,
    closeDialog,
    confirm,
  } = useDeletionPlan();

  const dialogRef = useRef<HTMLDivElement>(null);
  const cancelButtonRef = useRef<HTMLButtonElement>(null);
  const previouslyFocused = useRef<HTMLElement | null>(null);

  // Abre: guarda o foco anterior e leva o foco ao Cancelar (foco inicial).
  // Fecha: devolve o foco à vista de origem (acessibilidade, secção 5).
  useEffect(() => {
    if (!dialogOpen) return;
    previouslyFocused.current = document.activeElement as HTMLElement | null;
    cancelButtonRef.current?.focus();
    return () => previouslyFocused.current?.focus();
  }, [dialogOpen]);

  // ESC cancela (nunca durante a eliminação); clique fora cancela igual.
  useEffect(() => {
    if (!dialogOpen) return;
    function onKeyDown(event: KeyboardEvent) {
      if (event.key === "Escape" && phase === "confirming") closeDialog();
    }
    document.addEventListener("keydown", onKeyDown);
    return () => document.removeEventListener("keydown", onKeyDown);
  }, [dialogOpen, phase, closeDialog]);

  // Focus trap: Tab circula dentro do diálogo.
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
    if (dialogOpen && phase === "done") void useWorkspace.getState().capacity();
  }, [dialogOpen, phase]);
  if (!dialogOpen) return null;

  const deletedCount =
    results?.filter((r) => r.status === "deleted").length ?? 0;
  const freedBytes =
    results?.reduce((total, r) => total + r.freedBytes, 0) ?? 0;
  const failed = (results?.length ?? 0) - deletedCount;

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
            <p className="dialog-summary" role="status" aria-live="polite">
              {DELETE_DIALOG_MESSAGES.summary(
                checkedItems.length,
                formatSize(checkedBytes),
              )}
            </p>

            <p className="fail">
              {isDemo
                ? "Demonstração: nenhum ficheiro real será apagado."
                : "A eliminação é permanente e inclui todo o conteúdo das pastas selecionadas."}
            </p>
            {!isDemo && checkedItems.some(item => item.registry) && (
              <p>Antes de remover cada chave, guardamos uma cópia em %LOCALAPPDATA%\Cleanarator\Registo. Sem cópia, a chave não será removida.</p>
            )}
            {groups.map(([label, items]) => (
              <CategoryGroup key={label} label={label} items={items} />
            ))}

            {nonDeletable.length > 0 && (
              <section className="dialog-nondeletable">
                <h4>{DELETE_DIALOG_MESSAGES.nonDeletableTitle}</h4>
                <ul>
                  {nonDeletable.map((item) => (
                    <li key={item.path}>
                      <span className="path">{item.path}</span>
                      <span className="dim"> — {nonDeletableReason(item)}</span>
                    </li>
                  ))}
                </ul>
              </section>
            )}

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
                className="btn danger"
                disabled={checkedItems.length === 0}
                onClick={() => void confirm()}
              >
                {DELETE_DIALOG_MESSAGES.confirmButton(checkedItems.length)}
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
            <p>{DELETE_DIALOG_MESSAGES.reportSummary(deletedCount, failed)}</p>
            {failed > 0 && (
              <section className="dialog-nondeletable">
                <h4>{DELETE_DIALOG_MESSAGES.reportFailedTitle}</h4>
                <ul>
                  {results
                    .filter((result) => result.status !== "deleted")
                    .map((result) => (
                      <li key={result.path}>
                        <span className="path">{result.path}</span>
                        <span className="fail">
                          {" "}
                          —{" "}
                          {result.detail ??
                            DELETE_STATUS_MESSAGES[result.status]}
                        </span>
                      </li>
                    ))}
                </ul>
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

/** Motivo pelo qual um item não é apagável: o da remoção (ex.: volume
 * Docker) quando existir, ou o caminho protegido por omissão. */
function nonDeletableReason(item: PlanItem): string {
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
      <ul>
        {items.map((item) => (
          <ItemRow key={item.path} item={item} />
        ))}
      </ul>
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
    </li>
  );
}
