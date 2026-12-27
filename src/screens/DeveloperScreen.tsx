import { isDemo } from "../api";
import { useEffect, useMemo } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { Screen } from "../components/Screen";
import { useDeveloperAnalysis } from "../state/developer";
import {
  isDeletablePlanItem,
  useDeletionPlan,
  type PlanItem,
} from "../state/cleanup";
import {
  DEV_ARTIFACT_TYPE_LABELS,
  DEV_NOT_REMOVABLE_MESSAGES,
  DEVELOPER_MESSAGES,
  DOCKER_UNAVAILABLE_MESSAGES,
  SCAN_ERROR_MESSAGES,
} from "../i18n/messages";
import { formatSize } from "../lib/format";
import type {
  DevArtifact,
  DevRootReport,
  DeveloperScanReport,
  DockerReport,
} from "../api";

const CONTEXT_TITLE = "Limpeza Developer";

/** Vista Limpeza Developer (FR-08/09/10): só as pastas raiz escolhidas pelo
 * utilizador são varridas — nunca o disco inteiro. A vista nunca apaga: mede,
 * deixa selecionar e envia a lista confirmada pelo diálogo transversal (P-04). */
export function DeveloperScreen() {
  const { roots, status, report, addRoots, removeRoot, analyze } =
    useDeveloperAnalysis();
  const { candidates, checked, dialogOpen, setCandidates, openDialog } =
    useDeletionPlan();

  useEffect(
    () =>
      useDeletionPlan.subscribe((current, previous) => {
        if (
          previous.dialogOpen &&
          previous.phase === "done" &&
          !current.dialogOpen
        )
          void analyze();
      }),
    [analyze],
  );

  // Cada análise nova repõe o plano: seleção antiga não sobrevive.
  useEffect(() => {
    if (status !== "done" || !report) return;
    setCandidates(buildPlanItems(report));
  }, [status, report, setCandidates]);

  async function chooseFolders() {
    useDeletionPlan.getState().closeDialog();
    const chosen = isDemo
      ? ["C:\\Projetos"]
      : await open({ directory: true, multiple: true });
    const paths = Array.isArray(chosen) ? chosen : chosen ? [chosen] : [];
    if (paths.length > 0) addRoots(paths);
  }

  function runAnalysis() {
    useDeletionPlan.getState().closeDialog();
    void analyze();
  }

  const hasResults = status === "done" && report !== null;
  const checkedCount = candidates.filter(
    (item) => isDeletablePlanItem(item) && checked.has(item.path),
  ).length;
  const checkedBytes = candidates
    .filter((item) => isDeletablePlanItem(item) && checked.has(item.path))
    .reduce((total, item) => total + item.sizeBytes, 0);

  return (
    <Screen id="developer">
      <div className="clean-toolbar">
        <button
          type="button"
          className="btn"
          disabled={status === "analyzing" || dialogOpen}
          onClick={() => void chooseFolders()}
        >
          {roots.length === 0
            ? DEVELOPER_MESSAGES.chooseFoldersButton
            : DEVELOPER_MESSAGES.addMoreButton}
        </button>
        <button
          type="button"
          className="btn"
          disabled={roots.length === 0 || status === "analyzing" || dialogOpen}
          onClick={runAnalysis}
        >
          {status === "analyzing"
            ? DEVELOPER_MESSAGES.analyzing
            : status === "done"
              ? DEVELOPER_MESSAGES.reanalyzeButton
              : DEVELOPER_MESSAGES.analyzeButton}
        </button>
        {status === "analyzing" && (
          <p role="status" aria-live="polite" className="dim">
            {DEVELOPER_MESSAGES.analyzing}
          </p>
        )}
        {status === "error" && (
          <p role="alert" className="fail">
            {DEVELOPER_MESSAGES.loadError}
          </p>
        )}
      </div>

      <p className="dim dev-hint">{DEVELOPER_MESSAGES.intro}</p>

      {roots.length === 0 ? (
        <p className="panel empty">
          <strong>{DEVELOPER_MESSAGES.noRootsTitle}. </strong>
          {DEVELOPER_MESSAGES.noRootsBody}
        </p>
      ) : (
        <ul className="dev-roots" aria-label={DEVELOPER_MESSAGES.rootsLabel}>
          {roots.map((root) => (
            <li key={root}>
              <span className="path">{root}</span>
              <button
                type="button"
                className="btn dev-root-remove"
                aria-label={DEVELOPER_MESSAGES.removeRoot(root)}
                disabled={status === "analyzing" || dialogOpen}
                onClick={() => removeRoot(root)}
              >
                ✕
              </button>
            </li>
          ))}
        </ul>
      )}

      {hasResults && report && (
        <>
          <div className="clean-cards dev-cards">
            {report.roots.map((root) => (
              <RootCard key={root.path} root={root} />
            ))}
            <DockerCard docker={report.docker} />
          </div>

          <div className="clean-selection">
            <p role="status" aria-live="polite">
              {DEVELOPER_MESSAGES.selectionSummary(
                checkedCount,
                formatSize(checkedBytes),
              )}
            </p>
            <button
              type="button"
              className="btn"
              disabled={checkedCount === 0 || dialogOpen}
              onClick={() => openDialog(CONTEXT_TITLE)}
            >
              {DEVELOPER_MESSAGES.cleanButton}
            </button>
          </div>
        </>
      )}
    </Screen>
  );
}

/** Constrói o plano de eliminação a partir da análise: artefactos por pasta
 * + imagens/volumes Docker. Cada item traz o seu modo de remoção. */
function buildPlanItems(report: DeveloperScanReport): PlanItem[] {
  const items: PlanItem[] = [];
  const push = (artifact: DevArtifact) =>
    items.push({
      path: artifact.path,
      // Docker não é sistema de ficheiros; o campo só serve de forma.
      kind: "directory",
      sizeBytes: artifact.sizeBytes,
      protected: artifact.protected,
      categoryId: artifact.artifactType,
      categoryLabel: DEV_ARTIFACT_TYPE_LABELS[artifact.artifactType],
      removal: artifact.removal,
    });
  for (const root of report.roots) {
    for (const artifact of root.artifacts) push(artifact);
  }
  for (const image of report.docker.danglingImages) push(image);
  for (const volume of report.docker.unusedVolumes) push(volume);
  return items;
}

/** Cartão de uma pasta raiz: artefactos detetados só ali (FR-08), medidos
 * (FR-09), com seleção explícita por artefacto (FR-10). */
function RootCard({ root }: { root: DevRootReport }) {
  const totals = useMemo(
    () => aggregateByType(root.artifacts),
    [root.artifacts],
  );
  const totalBytes = root.artifacts.reduce(
    (total, a) => total + a.sizeBytes,
    0,
  );

  return (
    <section className="panel clean-card dev-card">
      <header>
        <h3 className="path dev-root-path">{root.path}</h3>
        {root.error === null && (
          <p>
            {DEVELOPER_MESSAGES.summary(
              root.artifacts.length,
              formatSize(totalBytes),
            )}
          </p>
        )}
      </header>

      {root.error !== null ? (
        <p role="status" className="dim">
          {root.error.code === "accessDenied"
            ? DEVELOPER_MESSAGES.accessDenied
            : `${DEVELOPER_MESSAGES.rootError} ${SCAN_ERROR_MESSAGES[root.error.code]}`}
        </p>
      ) : root.artifacts.length === 0 ? (
        <p className="dim">
          <strong>{DEVELOPER_MESSAGES.emptyRootTitle}. </strong>
          {DEVELOPER_MESSAGES.emptyRootBody}
        </p>
      ) : (
        <>
          <div className="dev-type-totals" aria-label="Agregado por tipo">
            {totals.map(([type, count, bytes]) => (
              <span key={type} className="dev-type-total">
                {DEV_ARTIFACT_TYPE_LABELS[type]}: {count} · {formatSize(bytes)}
              </span>
            ))}
          </div>
          <ul className="dev-artifacts">
            {root.artifacts.map((artifact) => (
              <ArtifactRow key={artifact.path} artifact={artifact} />
            ))}
          </ul>
        </>
      )}
    </section>
  );
}

/** Cartão Docker: disponível → imagens dangling + volumes não utilizados;
 * indisponível → motivo, sem falhar a operação inteira. */
function DockerCard({ docker }: { docker: DockerReport }) {
  return (
    <section className="panel clean-card dev-card">
      <header>
        <h3>{DEVELOPER_MESSAGES.dockerTitle}</h3>
      </header>

      {!docker.available && docker.reason !== null ? (
        <p role="status" className="dim">
          {DEVELOPER_MESSAGES.dockerUnavailable}{" "}
          {DOCKER_UNAVAILABLE_MESSAGES[docker.reason]}
          {docker.detail ? ` (${docker.detail})` : ""}
        </p>
      ) : (
        <>
          <h4 className="dev-subtitle">
            {DEVELOPER_MESSAGES.dockerImagesTitle}
          </h4>
          {docker.danglingImages.length === 0 ? (
            <p className="dim">{DEVELOPER_MESSAGES.dockerNone}</p>
          ) : (
            <ul className="dev-artifacts">
              {docker.danglingImages.map((artifact) => (
                <ArtifactRow key={artifact.path} artifact={artifact} />
              ))}
            </ul>
          )}

          <h4 className="dev-subtitle">
            {DEVELOPER_MESSAGES.dockerVolumesTitle}
          </h4>
          {docker.unusedVolumes.length === 0 ? (
            <p className="dim">{DEVELOPER_MESSAGES.dockerNone}</p>
          ) : (
            <>
              <p className="dim">{DEVELOPER_MESSAGES.dockerVolumesNote}</p>
              <ul className="dev-artifacts">
                {docker.unusedVolumes.map((artifact) => (
                  <ArtifactRow key={artifact.path} artifact={artifact} />
                ))}
              </ul>
            </>
          )}
        </>
      )}
    </section>
  );
}

/** Linha de artefacto: tipo, caminho e espaço (FR-09) com seleção explícita
 * por artefacto (FR-10). Não apagáveis mostram o motivo — nunca só cor. */
function ArtifactRow({ artifact }: { artifact: DevArtifact }) {
  const toggleItem = useDeletionPlan((state) => state.toggleItem);
  const checked = useDeletionPlan((state) => state.checked.has(artifact.path));
  const deletable =
    !artifact.protected && artifact.removal.code !== "notRemovable";
  const label = DEV_ARTIFACT_TYPE_LABELS[artifact.artifactType];

  return (
    <li
      className={`dev-artifact${deletable ? "" : " dev-artifact-nondeletable"}`}
    >
      {deletable ? (
        <label>
          <input
            type="checkbox"
            checked={checked}
            onChange={() => toggleItem(artifact.path)}
            aria-label={`${label} — ${artifact.path}`}
          />
          <span className="dev-type">{label}</span>
          <span className="path">{artifact.path}</span>
          <span className="dim dev-size">{formatSize(artifact.sizeBytes)}</span>
        </label>
      ) : (
        <div className="dev-nondeletable-line">
          <span className="dev-type">{label}</span>
          <span className="path">{artifact.path}</span>
          <span className="dim dev-size">{formatSize(artifact.sizeBytes)}</span>
          <span className="dim dev-reason">
            —{" "}
            {artifact.removal.code === "notRemovable"
              ? DEV_NOT_REMOVABLE_MESSAGES[artifact.removal.reason]
              : DEV_NOT_REMOVABLE_MESSAGES.protected}
          </span>
        </div>
      )}
    </li>
  );
}

/** Agregado por tipo (FR-09): [tipo, nº de artefactos, bytes]. */
function aggregateByType(
  artifacts: DevArtifact[],
): [DevArtifact["artifactType"], number, number][] {
  const totals = new Map<DevArtifact["artifactType"], [number, number]>();
  for (const artifact of artifacts) {
    const entry = totals.get(artifact.artifactType) ?? [0, 0];
    entry[0] += 1;
    entry[1] += artifact.sizeBytes;
    totals.set(artifact.artifactType, entry);
  }
  return [...totals.entries()].map(([type, [count, bytes]]) => [
    type,
    count,
    bytes,
  ]);
}
