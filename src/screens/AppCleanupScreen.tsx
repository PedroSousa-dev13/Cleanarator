// M5.1 — Limpeza por aplicação: cartões por app com as pastas de cache
// conhecidas, badges de risco/idade, aviso «fecha a app» (lista os
// executáveis em execução — nunca os mata) e o diálogo de confirmação
// transversal (Reciclagem por predefinição). Nada é apagado sem confirmação
// (D-04); a remoção reutiliza `useDeletionPlan` + `delete_items`.

import { useEffect, useMemo, useState } from "react";
import { Screen } from "../components/Screen";
import { useAppCleanupAnalysis } from "../state/appCleanup";
import { useDeletionPlan, type PlanItem } from "../state/cleanup";
import { listAppProcesses } from "../api";
import {
  APP_CLEANUP_MESSAGES,
  APP_RULE_RISK_LABELS,
  SYSTEM_CLEAN_MESSAGES,
} from "../i18n/messages";
import { formatSize } from "../lib/format";
import type {
  AppCleanupGroup,
  AppCleanupItem,
  RunningProcess,
} from "../api";

export function AppCleanupScreen() {
  const { status, report, analyze } = useAppCleanupAnalysis();
  const { candidates, checked, dialogOpen, setCandidates, openDialog } =
    useDeletionPlan();
  /** Executáveis em execução por `appId` (só listagem — nunca se mata nada). */
  const [running, setRunning] = useState<Record<string, RunningProcess[]>>({});

  const groups = useMemo(() => report?.apps ?? [], [report]);

  // Plano de eliminação: nada pré-selecionado (conservador, como no Developer).
  useEffect(() => {
    if (status !== "done") return;
    setCandidates(
      groups.flatMap((group) => group.items.map((item) => toPlanItem(group, item))),
      false,
    );
  }, [status, groups, setCandidates]);

  // Re-analisa após fechar o diálogo de confirmação.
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

  // Aviso «fecha a app»: lista os executáveis em execução das apps que exigem
  // fecho (IPC de só listagem; a app nunca fecha processos).
  useEffect(() => {
    if (status !== "done") return;
    const closable = groups.filter((group) => group.requiresClose);
    if (closable.length === 0) return;
    let cancelled = false;
    void Promise.all(
      closable.map(async (group) => {
        try {
          return [group.appId, await listAppProcesses(group.appId)] as const;
        } catch {
          return [group.appId, []] as const;
        }
      }),
    ).then((entries) => {
      if (!cancelled) setRunning(Object.fromEntries(entries));
    });
    return () => {
      cancelled = true;
    };
  }, [status, groups]);

  const recheckRunning = async (appId: string) => {
    try {
      const processes = await listAppProcesses(appId);
      setRunning((current) => ({ ...current, [appId]: processes }));
    } catch {
      // Mantém a lista anterior — o aviso continua conservador.
    }
  };

  const deletable = candidates.filter(
    (item) => !item.protected && !item.excluded && checked.has(item.path),
  );
  const checkedBytes = deletable.reduce((total, item) => total + item.sizeBytes, 0);

  return (
    <Screen id="apps">
      <div className="clean-toolbar">
        <button
          type="button"
          className="btn"
          disabled={status === "analyzing" || dialogOpen}
          onClick={() => {
            useDeletionPlan.getState().closeDialog();
            void analyze();
          }}
        >
          {status === "analyzing"
            ? APP_CLEANUP_MESSAGES.analyzing
            : status === "done"
              ? APP_CLEANUP_MESSAGES.reanalyzeButton
              : APP_CLEANUP_MESSAGES.analyzeButton}
        </button>
        {status === "analyzing" && (
          <p role="status" aria-live="polite" className="dim">
            {APP_CLEANUP_MESSAGES.analyzing}
          </p>
        )}
        {status === "error" && (
          <p role="alert" className="fail">
            {APP_CLEANUP_MESSAGES.loadError}
          </p>
        )}
      </div>

      {status === "idle" && (
        <p className="panel empty">
          <strong>{APP_CLEANUP_MESSAGES.notAnalyzedTitle}. </strong>
          {APP_CLEANUP_MESSAGES.notAnalyzedBody}
        </p>
      )}

      {status === "done" && groups.length === 0 && (
        <p className="panel empty">
          <strong>{APP_CLEANUP_MESSAGES.emptyStateTitle}. </strong>
          {APP_CLEANUP_MESSAGES.emptyStateBody}
        </p>
      )}

      {status === "done" && groups.length > 0 && (
        <>
          <div className="panel categories">
            {groups.map((group) => (
              <AppCard
                key={group.appId}
                group={group}
                running={running[group.appId] ?? []}
                onRecheck={recheckRunning}
              />
            ))}
          </div>

          <div className="clean-selection">
            <p role="status" aria-live="polite">
              {APP_CLEANUP_MESSAGES.selectionSummary(
                deletable.length,
                formatSize(checkedBytes),
              )}
            </p>
            <button
              type="button"
              className="btn primary"
              disabled={deletable.length === 0 || dialogOpen}
              onClick={() => openDialog(APP_CLEANUP_MESSAGES.contextTitle)}
            >
              {APP_CLEANUP_MESSAGES.previewButton}
            </button>
          </div>
        </>
      )}
    </Screen>
  );
}

function AppCard({
  group,
  running,
  onRecheck,
}: {
  group: AppCleanupGroup;
  running: RunningProcess[];
  onRecheck: (appId: string) => void;
}) {
  const { setCategoryChecked, candidates, checked } = useDeletionPlan();
  const deletable = group.items.filter(
    (item) => !item.protected && !item.excluded,
  );
  const selected = deletable.filter((item) => checked.has(item.path));
  const all = deletable.length > 0 && selected.length === deletable.length;
  const toggle = useDeletionPlan((s) => s.toggleItem);

  return (
    <div className="category">
      <input
        type="checkbox"
        aria-label={APP_CLEANUP_MESSAGES.selectAppAria(group.displayName)}
        ref={(node) => {
          if (node) node.indeterminate = !all && selected.length > 0;
        }}
        checked={all}
        disabled={!deletable.length || !candidates.length}
        onChange={() => setCategoryChecked(group.appId, !all)}
      />
      <details>
        <summary>
          <span>
            {group.displayName}
            {group.requiresClose && (
              <small>{APP_CLEANUP_MESSAGES.requiresCloseBadge}</small>
            )}
          </span>
          <span className="ok">
            {formatSize(group.totalBytes)}
            <small>
              {APP_CLEANUP_MESSAGES.itemsCount(group.items.length)}
            </small>
          </span>
        </summary>
        {group.requiresClose && running.length > 0 && (
          <div>
            <p className="fail">
              <strong>{APP_CLEANUP_MESSAGES.runningAppsTitle}: </strong>
              {running
                .map((process) => `${process.name} (PID ${process.pid})`)
                .join(", ")}
            </p>
            <p className="dim">{APP_CLEANUP_MESSAGES.runningAppsNote}</p>
            <button
              type="button"
              className="text"
              onClick={() => onRecheck(group.appId)}
            >
              {APP_CLEANUP_MESSAGES.recheckRunningButton}
            </button>
          </div>
        )}
        <div className="file-list">
          {group.items.map((item) => (
            <ItemRow key={item.path} item={item} checked={checked.has(item.path)} onToggle={toggle} />
          ))}
        </div>
      </details>
    </div>
  );
}

function ItemRow({
  item,
  checked,
  onToggle,
}: {
  item: AppCleanupItem;
  checked: boolean;
  onToggle: (path: string) => void;
}) {
  const age = itemAge(item.lastModifiedMs);
  return (
    <label>
      <input
        type="checkbox"
        disabled={item.protected || item.excluded}
        checked={!item.excluded && checked}
        onChange={() => onToggle(item.path)}
      />
      <span className="path">{item.path}</span>
      <small>
        {item.excluded
          ? SYSTEM_CLEAN_MESSAGES.excludedBadge
          : item.protected
            ? SYSTEM_CLEAN_MESSAGES.protectedBadge
            : formatSize(item.sizeBytes)}
        {" · "}
        {APP_RULE_RISK_LABELS[item.risk]}
        {age ? ` · ${age}` : ""}
      </small>
    </label>
  );
}

function toPlanItem(group: AppCleanupGroup, item: AppCleanupItem): PlanItem {
  return {
    path: item.path,
    kind: "directory",
    sizeBytes: item.sizeBytes,
    protected: item.protected,
    excluded: item.excluded,
    categoryId: group.appId,
    categoryLabel: group.displayName,
  };
}

/** Idade do conteúdo (mesma escala do Developer: hoje / dias / meses / anos). */
function itemAge(lastModifiedMs: number | null): string | null {
  if (lastModifiedMs === null) return null;
  const days = Math.floor((Date.now() - lastModifiedMs) / 86_400_000);
  if (days <= 0) return APP_CLEANUP_MESSAGES.ageToday;
  if (days < 30) return APP_CLEANUP_MESSAGES.ageDays(days);
  const months = Math.floor(days / 30);
  if (months < 12) return APP_CLEANUP_MESSAGES.ageMonths(months);
  return APP_CLEANUP_MESSAGES.ageYears(Math.floor(days / 365));
}