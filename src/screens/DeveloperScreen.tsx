import { isDemo } from "../api";
import { useEffect, useMemo, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { Screen } from "../components/Screen";
import { FolderPlus, ScanSearch, ChevronRight, Archive, X } from "lucide-react";
import { useCurrentView } from "../state/useCurrentView";
import { useDeveloperAnalysis, type DevMode } from "../state/developer";
import { useDeletionPlan, type PlanItem } from "../state/cleanup";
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
  DevArtifactType,
  DeveloperScanReport,
  DockerReport,
} from "../api";

const toolNames: Record<DevArtifactType, string> = {
  rustTarget: "Rust / Cargo",
  cargoArchives: "Rust / Cargo",
  cargoSources: "Rust / Cargo",
  nodeModules: "Node.js",
  nextCache: "Next.js",
  npmCache: "npm",
  pnpmStore: "pnpm",
  yarnCache: "Yarn",
  pipCache: "Python / pip",
  pythonBytecode: "Python",
  gradleCache: "Java / Gradle",
  nugetCache: ".NET / NuGet",
  dockerImage: "Docker",
  dockerVolume: "Docker",
};
const labels = {
  tools: "Caches globais",
  projects: "Projetos",
  docker: "Docker",
};

export function DeveloperScreen() {
  const section = useCurrentView((s) => s.section);
  const mode =
    section === "projects" || section === "docker" ? section : "tools";
  return (
    <Screen id="developer">
      <Analysis key={mode} mode={mode} />
    </Screen>
  );
}

function Analysis({ mode }: { mode: DevMode }) {
  const { roots, scans, addRoots, removeRoot, analyze } =
    useDeveloperAnalysis();
  const { status, report } = scans[mode];
  const { candidates, checked, dialogOpen, setCandidates, openDialog } =
    useDeletionPlan();
  const [folderError, setFolderError] = useState(false);
  const projects = mode === "projects";
  const busy = status === "analyzing" || dialogOpen;
  const artifacts = useMemo(() => (report ? collect(report) : []), [report]);
  useEffect(() => {
    setCandidates(artifacts.map(toPlan), false);
  }, [artifacts, setCandidates]);
  useEffect(
    () =>
      useDeletionPlan.subscribe((current, previous) => {
        if (
          previous.dialogOpen &&
          previous.phase === "done" &&
          !current.dialogOpen
        )
          void analyze(mode);
      }),
    [analyze, mode],
  );

  async function chooseFolders() {
    setFolderError(false);
    try {
      const chosen = isDemo
        ? [roots.includes("C:\\Projetos") ? "D:\\Trabalho" : "C:\\Projetos"]
        : await open({ directory: true, multiple: true });
      if (chosen) addRoots(Array.isArray(chosen) ? chosen : [chosen]);
    } catch {
      setFolderError(true);
    }
  }
  const selected = candidates.filter((item) => checked.has(item.path));
  const selectedSize = selected.reduce((sum, item) => sum + item.sizeBytes, 0);
  return (
    <>
      <div className="clean-toolbar">
        {projects && (
          <button className="btn" disabled={busy} onClick={chooseFolders}>
            <FolderPlus />
            {roots.length
              ? DEVELOPER_MESSAGES.addMoreButton
              : DEVELOPER_MESSAGES.chooseFoldersButton}
          </button>
        )}
        <button
          className="btn primary"
          disabled={busy || (projects && !roots.length)}
          onClick={() => analyze(mode)}
        >
          <ScanSearch />
          {status === "analyzing"
            ? "A analisar…"
            : report
              ? "Analisar novamente"
              : `Analisar ${mode === "docker" ? "Docker" : labels[mode].toLowerCase()}`}
        </button>
        {status === "error" && (
          <p className="fail" role="alert">
            {DEVELOPER_MESSAGES.loadError}
          </p>
        )}
        {folderError && (
          <p className="fail" role="alert">
            Não foi possível abrir o seletor de pastas.
          </p>
        )}
      </div>
      {projects && roots.length > 0 && (
        <ul className="dev-roots" aria-label="Pastas escolhidas">
          {roots.map((root) => (
            <li key={root}>
              <span className="path">{root}</span>
              <button
                className="icon"
                disabled={busy}
                aria-label={DEVELOPER_MESSAGES.removeRoot(root)}
                onClick={() => removeRoot(root)}
              >
                <X />
              </button>
            </li>
          ))}
        </ul>
      )}
      {!report && (
        <div className="panel dev-intro" role="status">
          <Archive />
          <div>
            <h3>
              {status === "analyzing"
                ? "A medir o espaço ocupado…"
                : projects
                  ? "Pastas de trabalho"
                  : mode === "docker"
                    ? "Motor Docker local"
                    : "Pastas conhecidas do teu perfil"}
            </h3>
            <p className="dim">
              {projects
                ? "Procura target, node_modules, .next\\cache e __pycache__ nas pastas que escolheres, até oito níveis de profundidade."
                : mode === "docker"
                  ? "A análise consulta a linha de comandos do Docker. Não precisas de escolher uma pasta."
                  : "A análise mede apenas as caches conhecidas, sem percorrer todo o disco. Não inclui as ferramentas instaladas pelo Cargo nem as credenciais."}
            </p>
            {mode === "tools" && (
              <details>
                <summary>Ver localizações de análise</summary>
                <ul className="path">
                  <li>
                    CARGO_HOME (por defeito %USERPROFILE%\.cargo) →
                    registry\cache e registry\src
                  </li>
                  <li>
                    %LOCALAPPDATA% → npm-cache\_cacache, pnpm\store, Yarn\Cache,
                    pip\Cache e NuGet\v3-cache
                  </li>
                  <li>%USERPROFILE% → .gradle\caches</li>
                </ul>
              </details>
            )}
          </div>
        </div>
      )}
      {report && (
        <>
          {report.roots.map(
            (root) =>
              root.error && (
                <p className="fail path" role="alert" key={root.path}>
                  {root.path} — {SCAN_ERROR_MESSAGES[root.error.code]}
                </p>
              ),
          )}
          {report.docker ? (
            <DockerCard docker={report.docker} />
          ) : !artifacts.length ? (
            <p className="panel dim">
              Não foram encontrados artefactos nas localizações acessíveis.
            </p>
          ) : (
            <Ranking artifacts={artifacts} projects={projects} />
          )}
          {!!artifacts.length && (
            <div className="clean-selection">
              <p role="status">
                {DEVELOPER_MESSAGES.selectionSummary(
                  selected.length,
                  formatSize(selectedSize),
                )}
              </p>
              <button
                className="btn primary"
                disabled={!selected.length || busy}
                onClick={() => openDialog(`Developer · ${labels[mode]}`)}
              >
                Rever seleção
              </button>
            </div>
          )}
        </>
      )}
    </>
  );
}

function collect(report: DeveloperScanReport) {
  if (report.docker)
    return [...report.docker.danglingImages, ...report.docker.unusedVolumes];
  const unique = new Map<string, DevArtifact>();
  for (const root of report.roots)
    for (const a of root.artifacts) unique.set(a.path.toLowerCase(), a);
  return [...unique.values()].sort((a, b) => b.sizeBytes - a.sizeBytes);
}
function toPlan(item: DevArtifact): PlanItem {
  return {
    ...item,
    kind: "directory",
    categoryId: item.artifactType,
    categoryLabel: DEV_ARTIFACT_TYPE_LABELS[item.artifactType],
  };
}

function groupName(item: DevArtifact, projects: boolean) {
  if (!projects) return toolNames[item.artifactType];
  const parts = item.path.split(/[\\/]/);
  return parts
    .slice(
      0,
      item.artifactType === "nextCache" || item.artifactType === "yarnCache"
        ? -2
        : -1,
    )
    .join("\\");
}
function Ranking({
  artifacts,
  projects,
}: {
  artifacts: DevArtifact[];
  projects: boolean;
}) {
  const groups = useMemo(() => {
    const result = new Map<
      string,
      { name: string; items: DevArtifact[]; bytes: number }
    >();
    for (const item of artifacts) {
      const name = groupName(item, projects);
      const group = result.get(name) ?? {
        name,
        items: [] as DevArtifact[],
        bytes: 0,
      };
      group.items.push(item);
      group.bytes += item.sizeBytes;
      result.set(name, group);
    }
    return [...result.values()].sort((a, b) => b.bytes - a.bytes);
  }, [artifacts, projects]);
  const total = groups.reduce((sum, g) => sum + g.bytes, 0);
  return (
    <section className="panel ranking">
      <header className="between">
        <h3>Espaço por {projects ? "projeto" : "ferramenta"}</h3>
        <strong>{formatSize(total)}</strong>
      </header>
      <p className="dim">
        Tamanhos estimados. Fecha as ferramentas antes de limpar. Poderá ser
        necessário voltar a descarregar dependências ou recompilar.
      </p>
      {groups.map(({ name, items, bytes }, i) => (
        <details key={name} open={i === 0}>
          <summary>
            <ChevronRight />
            <span className="path">{name}</span>
            <span className="usage">
              <i
                style={{ width: `${(100 * bytes) / (groups[0].bytes || 1)}%` }}
              />
            </span>
            <strong>{formatSize(bytes)}</strong>
          </summary>
          <ul className="dev-artifacts">
            {items.map((item) => (
              <ArtifactRow artifact={item} key={item.path} />
            ))}
          </ul>
        </details>
      ))}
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
