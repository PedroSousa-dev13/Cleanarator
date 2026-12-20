import { useMemo } from "react";
import { Screen } from "../components/Screen";
import { useDeletionPlan, useSystemCleanAnalysis } from "../state/cleanup";
import { useDeveloperAnalysis } from "../state/developer";
import { useResidualAnalysis } from "../state/residuals";
import { useLastOperation } from "../state/lastOperation";
import { useCurrentView } from "../state/useCurrentView";
import { DASHBOARD_MESSAGES } from "../i18n/messages";
import { formatDateTime, formatSize } from "../lib/format";
import {
  sumDeveloperRecoverable,
  sumResidualRecoverable,
  sumSystemRecoverable,
  type Recoverable,
} from "../lib/dashboard";

/** Vista Dashboard (FR-15): soma das análises mais recentes por categoria +
 * resumo da última operação. Só leitura — nenhuma ação daqui apaga nada; as
 * análises são as mesmas das vistas de limpeza (stores partilhadas, P-03). */
export function DashboardScreen() {
  const system = useSystemCleanAnalysis();
  const developer = useDeveloperAnalysis();
  const residuals = useResidualAnalysis();
  const operation = useLastOperation((state) => state.operation);
  const dialogOpen = useDeletionPlan((state) => state.dialogOpen);
  const navigate = useCurrentView((state) => state.setCurrent);

  const systemRecoverable = useMemo(
    () => sumSystemRecoverable(system.reports),
    [system.reports],
  );
  const developerRecoverable = useMemo(
    () => sumDeveloperRecoverable(developer.report),
    [developer.report],
  );
  const residualRecoverable = useMemo(
    () => sumResidualRecoverable(residuals.items),
    [residuals.items],
  );
  const total = systemRecoverable.bytes + developerRecoverable.bytes + residualRecoverable.bytes;

  const anyAnalyzed =
    system.status === "done" || developer.status === "done" || residuals.detected;
  const allAnalyzed =
    system.status === "done" && developer.status === "done" && residuals.detected;
  const nothingRecoverable = allAnalyzed && total === 0;

  const operationFreed = operation
    ? operation.items.reduce(
        (sum, item) => (item.status === "deleted" ? sum + item.freedBytes : sum),
        0,
      )
    : 0;
  const operationDeleted = operation
    ? operation.items.filter((item) => item.status === "deleted").length
    : 0;
  const operationFailed = operation ? operation.items.length - operationDeleted : 0;

  return (
    <Screen id="dashboard">
      <p className="dim dash-intro">{DASHBOARD_MESSAGES.intro}</p>

      {!anyAnalyzed ? (
        <section className="panel empty dash-invite">
          <strong>{DASHBOARD_MESSAGES.inviteTitle}. </strong>
          {DASHBOARD_MESSAGES.inviteBody}
        </section>
      ) : (
        <section className="panel dash-total" aria-live="polite">
          <p className="dash-total-label">{DASHBOARD_MESSAGES.totalLabel}</p>
          {nothingRecoverable ? (
            <>
              <p className="dash-total-value dash-nothing">{DASHBOARD_MESSAGES.nothingTitle}</p>
              <p className="dim">
                {DASHBOARD_MESSAGES.nothingBody}{" "}
                {operation && DASHBOARD_MESSAGES.nothingWithOperation(formatSize(operationFreed))}
              </p>
            </>
          ) : (
            <p className="dash-total-value">{formatSize(total)}</p>
          )}
          <p className="dim dash-total-hint">{DASHBOARD_MESSAGES.totalHint}</p>
          {operation ? (
            <p className="dash-last-operation">
              <span>
                {DASHBOARD_MESSAGES.lastOperation(
                  formatDateTime(operation.finishedAt),
                  operation.source,
                  formatSize(operationFreed),
                  operationDeleted,
                  operationFailed,
                )}
              </span>
              <button type="button" className="btn" onClick={() => navigate("relatorio")}>
                {DASHBOARD_MESSAGES.viewReport}
              </button>
            </p>
          ) : (
            <p className="dim">{DASHBOARD_MESSAGES.noOperations}</p>
          )}
        </section>
      )}

      <div className="clean-cards dash-cards">
        {/* Limpeza do Sistema — análise da vista Limpeza do Sistema (Etapa 5). */}
        <section className="panel clean-card">
          <header>
            <h3>{DASHBOARD_MESSAGES.systemTitle}</h3>
            <p className="dim">{DASHBOARD_MESSAGES.systemHint}</p>
          </header>
          <CategoryBody
            status={system.status}
            busyText={DASHBOARD_MESSAGES.analyzingSystem}
            recoverable={systemRecoverable}
            analyzedAt={system.analyzedAt}
            analyzedLabel={DASHBOARD_MESSAGES.analyzedAt}
          />
          <button
            type="button"
            className="btn"
            disabled={system.status === "analyzing" || dialogOpen}
            onClick={() => void system.analyze()}
          >
            {system.status === "done"
              ? DASHBOARD_MESSAGES.reanalyzeButton
              : DASHBOARD_MESSAGES.analyzeButton}
          </button>
        </section>

        {/* Limpeza Developer — análise da vista Limpeza Developer (Etapa 6).
            Sem pastas escolhidas, a app nunca analisa: o cartão liga à vista. */}
        <section className="panel clean-card">
          <header>
            <h3>{DASHBOARD_MESSAGES.developerTitle}</h3>
            <p className="dim">{DASHBOARD_MESSAGES.developerHint}</p>
          </header>
          {developer.roots.length === 0 ? (
            <p className="dim dash-card-status">{DASHBOARD_MESSAGES.noRootsYet}</p>
          ) : (
            <CategoryBody
              status={developer.status}
              busyText={DASHBOARD_MESSAGES.analyzingDeveloper}
              recoverable={developerRecoverable}
              analyzedAt={null}
              analyzedLabel={DASHBOARD_MESSAGES.analyzedAt}
            />
          )}
          {developer.roots.length === 0 ? (
            <button type="button" className="btn" onClick={() => navigate("developer")}>
              {DASHBOARD_MESSAGES.chooseFolders}
            </button>
          ) : (
            <button
              type="button"
              className="btn"
              disabled={developer.status === "analyzing" || dialogOpen}
              onClick={() => void developer.analyze()}
            >
              {developer.status === "done"
                ? DASHBOARD_MESSAGES.reanalyzeButton
                : DASHBOARD_MESSAGES.analyzeButton}
            </button>
          )}
        </section>

        {/* Resíduos de desinstalação (Etapa 4) — a detecção corre por programa
            na vista Programas; o cartão mostra a última e liga lá. */}
        <section className="panel clean-card">
          <header>
            <h3>{DASHBOARD_MESSAGES.residualsTitle}</h3>
            <p className="dim">{DASHBOARD_MESSAGES.residualsHint}</p>
          </header>
          {residuals.detected && residuals.programName ? (
            <>
              <p>{DASHBOARD_MESSAGES.residualFor(residuals.programName)}</p>
              <p>
                {DASHBOARD_MESSAGES.itemsSummary(
                  residualRecoverable.count,
                  formatSize(residualRecoverable.bytes),
                )}
              </p>
              {residuals.detectedAt && (
                <p className="dim dash-card-time">
                  {DASHBOARD_MESSAGES.detectedAt(formatDateTime(residuals.detectedAt))}
                </p>
              )}
            </>
          ) : (
            <p className="dim dash-card-status">{DASHBOARD_MESSAGES.noResidualDetection}</p>
          )}
          <button type="button" className="btn" onClick={() => navigate("programas")}>
            {DASHBOARD_MESSAGES.findResiduals}
          </button>
        </section>
      </div>
    </Screen>
  );
}

/** Corpo de um cartão de análise: estado (sem análise / em curso / erro /
 * resultado) com progresso em `aria-live` — o estado nunca só por cor. */
function CategoryBody({
  status,
  busyText,
  recoverable,
  analyzedAt,
  analyzedLabel,
}: {
  status: "idle" | "analyzing" | "done" | "error";
  busyText: string;
  recoverable: Recoverable;
  analyzedAt: number | null;
  analyzedLabel: (when: string) => string;
}) {
  if (status === "analyzing") {
    return (
      <p role="status" aria-live="polite" className="dim dash-card-status">
        {busyText}
      </p>
    );
  }
  if (status === "error") {
    return (
      <p role="alert" className="fail dash-card-status">
        {DASHBOARD_MESSAGES.analyzeError}
      </p>
    );
  }
  if (status !== "done") {
    return <p className="dim dash-card-status">{DASHBOARD_MESSAGES.notAnalyzed}</p>;
  }
  return (
    <>
      {recoverable.count === 0 ? (
        <p className="dim dash-card-status">{DASHBOARD_MESSAGES.nothingInCategory}</p>
      ) : (
        <p>
          {DASHBOARD_MESSAGES.itemsSummary(recoverable.count, formatSize(recoverable.bytes))}
        </p>
      )}
      {analyzedAt && (
        <p className="dim dash-card-time">
          {analyzedLabel(formatDateTime(analyzedAt))}
        </p>
      )}
    </>
  );
}

