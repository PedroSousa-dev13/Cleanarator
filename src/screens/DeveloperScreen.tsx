import {
  compactVhdx,
  enableVhdxSparse,
  isDemo,
  listVhdxDisks,
  suggestDeveloperRoots,
} from "../api";
import { useEffect, useMemo, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { Screen } from "../components/Screen";
import {
  FolderPlus,
  ScanSearch,
  ChevronRight,
  Archive,
  HardDrive,
  X,
} from "lucide-react";
import { useCurrentView } from "../state/useCurrentView";
import { useDeveloperAnalysis, type DevMode } from "../state/developer";
import { useDeletionPlan, type PlanItem } from "../state/cleanup";
import {
  DEV_ARTIFACT_TYPE_LABELS,
  DEV_NOT_REMOVABLE_MESSAGES,
  DEVELOPER_MESSAGES,
  DOCKER_UNAVAILABLE_MESSAGES,
  SCAN_ERROR_MESSAGES,
  VHDX_MESSAGES,
} from "../i18n/messages";
import { formatSize } from "../lib/format";
import type {
  CompactRunResult,
  DevArtifact,
  DevArtifactType,
  DeveloperScanReport,
  DockerReport,
  VhdxDisk,
} from "../api";

const toolNames: Record<DevArtifactType, string> = {
  rustTarget: "Rust / Cargo",
  cargoArchives: "Rust / Cargo",
  cargoSources: "Rust / Cargo",
  nodeModules: "Node.js",
  nextCache: "Next.js",
  pythonToolCache: "Python",
  angularCache: "Angular",
  turboCache: "Turborepo",
  parcelCache: "Parcel",
  dotnetObj: ".NET",
  gradleBuild: "Gradle",
  cypressCache: "Cypress",
  electronCache: "Electron",
  npxCache: "npm",
  npmCache: "npm",
  pnpmStore: "pnpm",
  yarnCache: "Yarn",
  pipCache: "Python / pip",
  pythonBytecode: "Python",
  gradleCache: "Java / Gradle",
  nugetCache: ".NET / NuGet",
  dockerImage: "Docker",
  dockerVolume: "Docker",
  goBuildCache: "Go",
  goModCache: "Go",
  composerCache: "PHP / Composer",
  mavenRepository: "Java / Maven",
  condaPackages: "Python / conda",
  huggingFaceCache: "Hugging Face",
  ollamaModels: "Ollama",
  nugetPackages: ".NET / NuGet",
  playwrightBrowsers: "Playwright",
  puppeteerCache: "Puppeteer",
  unityLibrary: "Unity",
  bunCache: "Bun",
  denoCache: "Deno",
  uvCache: "Python / uv",
  poetryCache: "Python / Poetry",
  vsCodeCachedData: "VS Code",
  vcpkgCache: "C++ / vcpkg",
  conanCache: "C++ / Conan",
  cmakeCache: "C++ / CMake",
  nodeGypCache: "Node.js / node-gyp",
  dockerBuildxCache: "Docker / buildx",
  androidBuildCache: "Android",
  dockerBuildCache: "Docker",
};
const labels = DEVELOPER_MESSAGES.modeLabels;

export function DeveloperScreen() {
  const section = useCurrentView((s) => s.section);
  const mode =
    section === "wsl"
      ? "wsl"
      : section === "projects" || section === "docker"
        ? section
        : "tools";
  return (
    <Screen id="developer">
      {mode === "wsl" ? <VhdxPanel /> : <Analysis key={mode} mode={mode} />}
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
          previous.mode !== "simulate" &&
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
            ? DEVELOPER_MESSAGES.analyzingShort
            : report
              ? DEVELOPER_MESSAGES.reanalyzeButton
              : DEVELOPER_MESSAGES.analyzePrefix(
                  mode === "docker" ? "Docker" : labels[mode].toLowerCase(),
                )}
        </button>
        {status === "error" && (
          <p className="fail" role="alert">
            {DEVELOPER_MESSAGES.loadError}
          </p>
        )}
        {folderError && (
          <p className="fail" role="alert">
            {DEVELOPER_MESSAGES.folderPickerError}
          </p>
        )}
      </div>
      {projects && <RootSuggestions roots={roots} busy={busy} />}
      {projects && roots.length > 0 && (
        <ul className="dev-roots" aria-label={DEVELOPER_MESSAGES.rootsAriaLabel}>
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
                ? DEVELOPER_MESSAGES.measuringTitle
                : projects
                  ? DEVELOPER_MESSAGES.projectsTitle
                  : mode === "docker"
                    ? DEVELOPER_MESSAGES.dockerEngineTitle
                    : DEVELOPER_MESSAGES.toolsTitle}
            </h3>
            <p className="dim">
              {projects
                ? DEVELOPER_MESSAGES.projectsIntro
                : mode === "docker"
                  ? DEVELOPER_MESSAGES.dockerIntro
                  : DEVELOPER_MESSAGES.toolsIntro}
            </p>
            {mode === "tools" && (
              <details>
                <summary>{DEVELOPER_MESSAGES.locationsSummaryLabel}</summary>
                <ul className="path">
                  <li>{DEVELOPER_MESSAGES.cargoLocationsText}</li>
                  <li>{DEVELOPER_MESSAGES.localAppDataLocationsText}</li>
                  <li>{DEVELOPER_MESSAGES.gradleLocationText}</li>
                  <li>{DEVELOPER_MESSAGES.toolsLocationsExtraText}</li>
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
              {DEVELOPER_MESSAGES.noneFoundAccessible}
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
                onClick={() =>
                  openDialog(DEVELOPER_MESSAGES.reviewContextTitle(labels[mode]))
                }
              >
                {DEVELOPER_MESSAGES.reviewSelectionButton}
              </button>
            </div>
          )}
        </>
      )}
    </>
  );
}

// WP3: sugestões detetadas no perfil; nunca pré-selecionadas, só adicionadas
// por clique explícito do utilizador.
function RootSuggestions({ roots, busy }: { roots: string[]; busy: boolean }) {
  const addRoots = useDeveloperAnalysis((s) => s.addRoots);
  const [items, setItems] = useState<string[]>([]);
  useEffect(() => {
    let active = true;
    void suggestDeveloperRoots(roots).then((found) => {
      if (active) setItems(found);
    });
    return () => {
      active = false;
    };
  }, [roots]);
  if (!items.length) return null;
  return (
    <section className="panel clean-card dev-card">
      <header>
        <h3>{DEVELOPER_MESSAGES.suggestionsTitle}</h3>
      </header>
      <p className="dim">{DEVELOPER_MESSAGES.suggestionsIntro}</p>
      <ul className="dev-roots">
        {items.map((path) => (
          <li key={path}>
            <span className="path">{path}</span>
            <button
              className="btn"
              disabled={busy}
              onClick={() => addRoots([path])}
            >
              {DEVELOPER_MESSAGES.addSuggestionButton}
            </button>
          </li>
        ))}
      </ul>
    </section>
  );
}

function collect(report: DeveloperScanReport) {
  if (report.docker)
    return [
      ...report.docker.danglingImages,
      ...report.docker.buildCache,
      ...report.docker.unusedVolumes,
    ];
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
      ["nextCache", "yarnCache", "angularCache", "turboCache"].includes(item.artifactType)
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
        <h3>{DEVELOPER_MESSAGES.spaceByLabel(projects)}</h3>
        <strong>{formatSize(total)}</strong>
      </header>
      <p className="dim">
        {DEVELOPER_MESSAGES.estimatedNote}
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
          {docker.summary && (
            <>
              <h4 className="dev-subtitle">
                {DEVELOPER_MESSAGES.dockerSummaryTitle}
              </h4>
              <ul className="dev-roots">
                {(
                  [
                    ["images", docker.summary.images],
                    ["containers", docker.summary.containers],
                    ["localVolumes", docker.summary.localVolumes],
                    ["buildCache", docker.summary.buildCache],
                  ] as const
                ).map(([key, usage]) => (
                  <li key={key}>
                    <span className="path">
                      {DEVELOPER_MESSAGES.dockerSummaryLabels[key]}
                    </span>
                    <span className="dim dev-size">
                      {DEVELOPER_MESSAGES.dockerSummarySize}:{" "}
                      {formatSize(usage.sizeBytes)}
                    </span>
                    <span className="dev-chip">
                      {DEVELOPER_MESSAGES.dockerSummaryReclaimable}:{" "}
                      {formatSize(usage.reclaimableBytes)}
                    </span>
                  </li>
                ))}
              </ul>
            </>
          )}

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
            {DEVELOPER_MESSAGES.dockerBuildCacheTitle}
          </h4>
          {docker.buildCache.length === 0 ? (
            <p className="dim">{DEVELOPER_MESSAGES.dockerNone}</p>
          ) : (
            <>
              <p className="dim">{DEVELOPER_MESSAGES.dockerBuildCacheNote}</p>
              <ul className="dev-artifacts">
                {docker.buildCache.map((artifact) => (
                  <ArtifactRow key={artifact.path} artifact={artifact} />
                ))}
              </ul>
            </>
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

function artifactAge(lastModifiedMs: number | null): string | null {
  if (lastModifiedMs === null) return null;
  const days = Math.floor((Date.now() - lastModifiedMs) / 86_400_000);
  if (days <= 0) return DEVELOPER_MESSAGES.ageToday;
  if (days < 30) return DEVELOPER_MESSAGES.ageDays(days);
  const months = Math.floor(days / 30);
  if (months < 12) return DEVELOPER_MESSAGES.ageMonths(months);
  return DEVELOPER_MESSAGES.ageYears(Math.floor(days / 365));
}

function ArtifactMeta({ artifact }: { artifact: DevArtifact }) {
  const age = artifactAge(artifact.lastModifiedMs);
  return (
    <span className="dev-meta">
      <span className="dev-chip">
        {DEVELOPER_MESSAGES.impactLabels[artifact.impact]}
      </span>
      {age && <span className="dev-chip neutral">{age}</span>}
      {artifact.requiresClose && (
        <span className="dev-chip neutral">
          {DEVELOPER_MESSAGES.requiresCloseNote}
        </span>
      )}
      {artifact.requiresAdmin && (
        <span className="dev-chip neutral">
          {DEVELOPER_MESSAGES.adminBadge}
        </span>
      )}
    </span>
  );
}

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
          <span className="dim dev-size">{formatSize(artifact.sizeBytes)}</span>
          <span className="path">{artifact.path}</span>
          <ArtifactMeta artifact={artifact} />
        </label>
      ) : (
        <div className="dev-nondeletable-line">
          <span className="dev-type">{label}</span>
          <span className="dim dev-size">{formatSize(artifact.sizeBytes)}</span>
          <span className="path">{artifact.path}</span>
          <ArtifactMeta artifact={artifact} />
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

// M3.1 — discos virtuais WSL2 / Docker Desktop: só compactar, nunca apagar.
function VhdxPanel() {
  const [disks, setDisks] = useState<VhdxDisk[] | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const [confirmDisk, setConfirmDisk] = useState<VhdxDisk | null>(null);
  const [running, setRunning] = useState(false);
  const [sparseBusy, setSparseBusy] = useState("");
  const [sparseNotice, setSparseNotice] = useState("");
  const [result, setResult] = useState<CompactRunResult | null>(null);

  async function runSparse(disk: VhdxDisk) {
    setSparseBusy(disk.id);
    setSparseNotice("");
    try {
      const ok = await enableVhdxSparse(disk);
      setSparseNotice(ok ? VHDX_MESSAGES.sparseDone : VHDX_MESSAGES.sparseFailed);
      if (ok) await refresh();
    } catch {
      setSparseNotice(VHDX_MESSAGES.sparseFailed);
    } finally {
      setSparseBusy("");
    }
  }

  async function refresh() {
    setLoading(true);
    setError("");
    try {
      setDisks(await listVhdxDisks());
    } catch {
      setError(VHDX_MESSAGES.loadError);
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => {
    void refresh();
  }, []);

  async function runCompact() {
    if (!confirmDisk) return;
    setRunning(true);
    setError("");
    try {
      const outcome = await compactVhdx(confirmDisk);
      setResult(outcome);
      setConfirmDisk(null);
      if (outcome.status === "completed") await refresh();
    } catch {
      setError(VHDX_MESSAGES.failed);
      setConfirmDisk(null);
    } finally {
      setRunning(false);
    }
  }

  return (
    <>
      <div className="clean-toolbar">
        <button
          className="btn primary"
          disabled={loading || running}
          onClick={() => void refresh()}
        >
          <ScanSearch />
          {loading ? VHDX_MESSAGES.analyzing : VHDX_MESSAGES.analyzeButton}
        </button>
        {error && (
          <p className="fail" role="alert">
            {error}
          </p>
        )}
      </div>
      {!disks && !loading && (
        <div className="panel dev-intro" role="status">
          <HardDrive />
          <div>
            <h3>{VHDX_MESSAGES.title}</h3>
            <p className="dim">{VHDX_MESSAGES.intro}</p>
          </div>
        </div>
      )}
      {disks && !disks.length && (
        <p className="panel dim">{VHDX_MESSAGES.noneFound}</p>
      )}
      {disks && !!disks.length && (
        <section className="panel ranking vhdx-panel">
          <header className="between">
            <h3>{VHDX_MESSAGES.title}</h3>
            <strong>{formatSize(disks.reduce((s, d) => s + d.sizeBytes, 0))}</strong>
          </header>
          <p className="dim">{VHDX_MESSAGES.intro}</p>
          <p className="fail">{VHDX_MESSAGES.shutdownWarning}</p>
          {sparseNotice && (
            <p role="status" className="dim">
              {sparseNotice}
            </p>
          )}
          <ul className="vhdx-list">
            {disks.map((disk) => (
              <li className="vhdx-disk" key={disk.id}>
                <HardDrive />
                <div className="vhdx-info">
                  <strong>
                    {disk.distroName || disk.label}{" "}
                    <span className="dev-chip neutral">
                      {VHDX_MESSAGES.kindLabels[disk.kind]}
                    </span>
                    {disk.distroState && (
                      <span className="dev-chip neutral">
                        {VHDX_MESSAGES.stateLabels[
                          disk.distroState.toLowerCase() as keyof typeof VHDX_MESSAGES.stateLabels
                        ] ?? disk.distroState}
                      </span>
                    )}
                  </strong>
                  <span className="path">{disk.path}</span>
                </div>
                <span className="vhdx-size">
                  {VHDX_MESSAGES.sizeLabel(formatSize(disk.sizeBytes))}
                </span>
                {disk.kind === "wsl" && disk.sparseSupported && !!disk.distroName && (
                  <button
                    className="btn"
                    disabled={loading || running || !!sparseBusy}
                    onClick={() => void runSparse(disk)}
                  >
                    {VHDX_MESSAGES.sparseButton}
                  </button>
                )}
                <button
                  className="btn"
                  disabled={loading || running}
                  onClick={() => {
                    setResult(null);
                    setConfirmDisk(disk);
                  }}
                >
                  {VHDX_MESSAGES.compactButton}
                </button>
              </li>
            ))}
          </ul>
        </section>
      )}
      {result && (
        <div
          className={`panel ${result.status === "completed" ? "vhdx-done" : "fail"}`}
          role="status"
        >
          {result.status === "completed"
            ? VHDX_MESSAGES.done(
                formatSize(result.beforeBytes),
                formatSize(result.afterBytes),
                formatSize(result.savedBytes),
              )
            : VHDX_MESSAGES.statusLabels[result.status]}
          {!!result.steps.length && (
            <ul className="path">
              {result.steps.map((step, index) => (
                <li key={index}>
                  {VHDX_MESSAGES.stepLabels[step.step]}: {step.ok ? "OK" : "—"}
                </li>
              ))}
            </ul>
          )}
        </div>
      )}
      {confirmDisk && (
        <div
          className="dialog-backdrop"
          onClick={() => !running && setConfirmDisk(null)}
        >
          <div
            className="dialog"
            role="alertdialog"
            aria-modal="true"
            aria-label={VHDX_MESSAGES.confirmTitle(confirmDisk.label)}
            onClick={(event) => event.stopPropagation()}
          >
            <h3>{VHDX_MESSAGES.confirmTitle(confirmDisk.label)}</h3>
            <p className="path">{confirmDisk.path}</p>
            <p>{VHDX_MESSAGES.confirmBody(confirmDisk.path)}</p>
            <p className="dim">{VHDX_MESSAGES.confirmAdminNote}</p>
            {isDemo && <p className="dim">{VHDX_MESSAGES.demoNotice}</p>}
            {running ? (
              <p role="status" className="dialog-progress">
                {VHDX_MESSAGES.running}
              </p>
            ) : (
              <div className="dialog-buttons">
                <button
                  className="btn"
                  onClick={() => setConfirmDisk(null)}
                >
                  {VHDX_MESSAGES.cancelButton}
                </button>
                <button
                  className="btn primary"
                  onClick={() => void runCompact()}
                >
                  {VHDX_MESSAGES.confirmButton}
                </button>
              </div>
            )}
          </div>
        </div>
      )}
    </>
  );
}
