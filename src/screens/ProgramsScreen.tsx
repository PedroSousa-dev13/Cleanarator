import { useCurrentView } from "../state/useCurrentView";
import { useState, useEffect, useRef } from "react";
import { ArrowUpDown, PackageMinus, Radar, RefreshCw, Search, X } from "lucide-react";
import { open } from "@tauri-apps/plugin-dialog";
import {
  beginUninstallSnapshot,
  completeUninstallAnalysis,
  detectResiduals,
  getProgramIcon,
  listRunningUnder,
  runTracedInstall,
  uninstallProgram,
  type AnalysisSource,
  type InstalledProgram,
  type RegistryTarget,
  type Residual,
  type RunningProcess,
  type SnapshotCandidate,
  isDemo,
} from "../api";
import { Screen } from "../components/Screen";
import { useWorkspace } from "../state/workspace";
import { useLastOperation } from "../state/lastOperation";
import { useDeletionPlan, type PlanItem } from "../state/cleanup";
import {
  RESIDUAL_TYPE_LABELS,
  SNAPSHOT_GROUP_LABELS,
  SNAPSHOT_KIND_LABELS,
  UNINSTALL_FAILURE_MESSAGES,
  UNINSTALL_MESSAGES,
  PROGRAMS_MESSAGES,
} from "../i18n/messages";
import { formatSize } from "../lib/format";

const columns = PROGRAMS_MESSAGES.sortColumns;
type SortKey = keyof typeof columns;
const keys = Object.keys(columns) as SortKey[];
const key = (value: string) =>
  value
    .toLowerCase()
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "");
const command = (app: InstalledProgram) =>
  app.uninstallString ?? app.quietUninstallString;

function errorCode(error: unknown): string | null {
  if (error && typeof error === "object" && "code" in error) {
    const code = (error as { code: unknown }).code;
    return typeof code === "string" ? code : null;
  }
  return null;
}

// M2.4: cache em memória por caminho de `DisplayIcon` — evita repetir IPC
// por linha a cada re-render. Sem ícone → inicial do nome.
const iconCache = new Map<string, string | null>();

function ProgramIcon({
  displayIcon,
  name,
}: {
  displayIcon: string | null;
  name: string;
}) {
  const [src, setSrc] = useState<string | null>(() =>
    displayIcon ? (iconCache.get(displayIcon) ?? null) : null,
  );
  useEffect(() => {
    if (!displayIcon) {
      setSrc(null);
      return;
    }
    if (iconCache.has(displayIcon)) {
      setSrc(iconCache.get(displayIcon) ?? null);
      return;
    }
    let cancelled = false;
    getProgramIcon(displayIcon)
      .then((url) => {
        iconCache.set(displayIcon, url);
        if (!cancelled) setSrc(url);
      })
      .catch(() => {
        iconCache.set(displayIcon, null);
      });
    return () => {
      cancelled = true;
    };
  }, [displayIcon]);
  if (src) {
    return <img className="prog-icon" src={src} alt="" width={20} height={20} />;
  }
  return <span className="initial">{name[0] ?? "?"}</span>;
}

interface BatchResult {
  name: string;
  ok: boolean;
  message: string;
}

interface BatchState {
  phase: "running" | "done";
  total: number;
  done: number;
  current: string;
  results: BatchResult[];
}

interface WizardState {
  program: InstalledProgram;
  kind: "preview" | "uninstall" | "forced";
}

interface TracedNotice {
  status: "running" | "done" | "error";
  message: string;
}

export function ProgramsScreen() {
  const { programs, inventory, error, loading } = useWorkspace();
  const [query, setQuery] = useState("");
  const { section, setCurrent } = useCurrentView();
  const [column, setColumn] = useState<SortKey>("name");
  const [ascending, setAscending] = useState(true);
  const sort = section === "size" ? "sizeBytes" : section === "date" ? "installDate" : column;
  const asc = section === "installed" && ascending;
  const [selected, select] = useState<InstalledProgram>();
  const [wizard, setWizard] = useState<WizardState>();
  const [checkedPrograms, setCheckedPrograms] = useState<Set<string>>(new Set());
  const [batch, setBatch] = useState<BatchState | null>(null);
  const [traced, setTraced] = useState<TracedNotice | null>(null);

  const matches = programs
    .filter((p) => section === "installed" || p[sort] !== null)
    .filter((p) =>
      key([p.name, p.publisher, p.version].join(" ")).includes(
        key(query.trim()),
      ),
    )
    .sort((a, b) => {
      const x = a[sort],
        y = b[sort];
      return x === null
        ? y === null
          ? 0
          : 1
        : y === null
          ? -1
          : (asc ? 1 : -1) *
            String(x).localeCompare(String(y), "pt", { numeric: true });
    });
  const active = selected && matches.includes(selected) ? selected : undefined;
  const visibleNames = matches.map((p) => p.name);
  const allVisibleChecked =
    visibleNames.length > 0 && visibleNames.every((name) => checkedPrograms.has(name));
  const selectedCount = programs.filter((p) => checkedPrograms.has(p.name)).length;

  function toggleProgram(name: string) {
    setCheckedPrograms((prev) => {
      const next = new Set(prev);
      if (next.has(name)) next.delete(name);
      else next.add(name);
      return next;
    });
  }

  function toggleAllVisible() {
    setCheckedPrograms((prev) => {
      const next = new Set(prev);
      if (allVisibleChecked) visibleNames.forEach((name) => next.delete(name));
      else visibleNames.forEach((name) => next.add(name));
      return next;
    });
  }

  async function refreshPrograms() {
    setCheckedPrograms(new Set());
    await inventory();
  }

  async function runBatch() {
    const targets = programs.filter((p) => checkedPrograms.has(p.name));
    if (!targets.length || batch) return;
    setBatch({
      phase: "running",
      total: targets.length,
      done: 0,
      current: targets[0].name,
      results: [],
    });
    const results: BatchResult[] = [];
    for (let i = 0; i < targets.length; i += 1) {
      const program = targets[i];
      setBatch((prev) =>
        prev ? { ...prev, current: program.name, done: i } : prev,
      );
      let failure: string | null = null;
      const line = command(program);
      if (!line) {
        failure = PROGRAMS_MESSAGES.batchNoUninstaller;
      } else {
        try {
          const result = await uninstallProgram(line);
          if (result.status !== "success") {
            failure = result.failure
              ? UNINSTALL_FAILURE_MESSAGES[result.failure](result.exitCode)
              : UNINSTALL_MESSAGES.officialUnavailable;
          }
        } catch {
          failure = UNINSTALL_MESSAGES.uninstallStartError;
        }
      }
      results.push({ name: program.name, ok: !failure, message: failure ?? "" });
      setBatch((prev) =>
        prev ? { ...prev, done: i + 1, results: [...results] } : prev,
      );
    }
    await Promise.all([
      useWorkspace.getState().inventory(),
      useWorkspace.getState().capacity(),
    ]);
    useLastOperation.getState().record({
      finishedAt: Date.now(),
      source: PROGRAMS_MESSAGES.batchSource(results.length),
      items: results.map((result) => ({
        category: UNINSTALL_MESSAGES.officialCategory,
        path: result.name,
        status: result.ok ? ("deleted" as const) : ("failed" as const),
        freedBytes: 0,
        sizeBytes: 0,
        detail: result.ok ? null : result.message,
      })),
    });
    setCheckedPrograms(new Set());
    setBatch((prev) =>
      prev ? { ...prev, phase: "done", current: "", results: [...results] } : prev,
    );
  }

  async function traceInstall() {
    let installerPath: string | null = null;
    if (isDemo) {
      installerPath = "C:\\Instaladores\\AppDemoSetup.exe";
    } else {
      try {
        const picked = await open({
          multiple: false,
          directory: false,
          filters: [
            {
              name: PROGRAMS_MESSAGES.tracedFilterName,
              extensions: ["exe", "msi", "bat", "cmd"],
            },
          ],
        });
        installerPath = typeof picked === "string" ? picked : null;
      } catch {
        installerPath = null;
      }
    }
    if (!installerPath) return;
    setTraced({ status: "running", message: PROGRAMS_MESSAGES.tracedRunning });
    try {
      const result = await runTracedInstall(installerPath);
      await useWorkspace.getState().inventory();
      setTraced({
        status: "done",
        message: PROGRAMS_MESSAGES.tracedDone(
          result.programName,
          result.entryCount,
        ),
      });
    } catch (err) {
      const code = errorCode(err) ?? "io";
      setTraced({
        status: "error",
        message:
          PROGRAMS_MESSAGES.tracedErrors[code] ?? PROGRAMS_MESSAGES.tracedErrors.io,
      });
    }
  }

  return (
    <Screen id="programas">
      <div className="actions">
        <label className="search">
          <Search />
          <input
            type="search"
            aria-label={PROGRAMS_MESSAGES.searchLabel}
            placeholder={PROGRAMS_MESSAGES.searchPlaceholderFull}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
        </label>
        <button
          title={PROGRAMS_MESSAGES.refreshTitle}
          className="btn"
          disabled={loading}
          onClick={() => void refreshPrograms()}
        >
          <RefreshCw />
        </button>
        <button
          className="btn"
          title={PROGRAMS_MESSAGES.tracedButton}
          disabled={traced?.status === "running" || batch?.phase === "running"}
          onClick={() => void traceInstall()}
        >
          <Radar />
          {PROGRAMS_MESSAGES.tracedButton}
        </button>
        <button
          className="btn"
          disabled={selectedCount === 0 || batch?.phase === "running" || loading}
          onClick={() => void runBatch()}
        >
          <PackageMinus />
          {PROGRAMS_MESSAGES.batchUninstallButton(selectedCount)}
        </button>
        <button
          className="btn"
          disabled={!active || loading}
          onClick={() => active && setWizard({ program: active, kind: "preview" })}
        >
          {PROGRAMS_MESSAGES.findResidualsButton}
        </button>
        <button
          className="btn primary"
          disabled={!active || loading}
          onClick={() =>
            active &&
            setWizard({
              program: active,
              kind: command(active) ? "uninstall" : "forced",
            })
          }
        >
          <PackageMinus />
          {PROGRAMS_MESSAGES.uninstallButton}
        </button>
      </div>
      {traced && (
        <p
          className={traced.status === "error" ? "fail" : "ok"}
          role="status"
          aria-live="polite"
        >
          {traced.message}{" "}
          {traced.status !== "running" && (
            <button
              className="icon"
              aria-label={PROGRAMS_MESSAGES.dismissNotice}
              onClick={() => setTraced(null)}
            >
              <X />
            </button>
          )}
        </p>
      )}
      {active && !command(active) && (
        <p>{PROGRAMS_MESSAGES.noUninstaller}</p>
      )}
      {loading || error || !matches.length ? (
        <p className="panel">
          {loading
            ? PROGRAMS_MESSAGES.loading
            : error
              ? PROGRAMS_MESSAGES.registryLoadError
              : query
                ? PROGRAMS_MESSAGES.noMatches
                : PROGRAMS_MESSAGES.empty}
        </p>
      ) : (
        <>
          <div className="panel rows table-wrap">
            <table>
              <thead>
                <tr>
                  <th className="select-col">
                    <input
                      type="checkbox"
                      aria-label={PROGRAMS_MESSAGES.selectAllVisible}
                      checked={allVisibleChecked}
                      onChange={toggleAllVisible}
                    />
                  </th>
                  {keys.map((k) => (
                    <th
                      key={k}
                      aria-sort={
                        sort === k ? (asc ? "ascending" : "descending") : "none"
                      }
                    >
                      <button
                        onClick={() => {
                          setCurrent("programas");
                          setAscending(sort === k ? !asc : k !== "sizeBytes");
                          setColumn(k);
                        }}
                      >
                        {columns[k]} {sort === k && <ArrowUpDown />}
                      </button>
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {matches.map((p, i) => (
                  <tr
                    key={i}
                    aria-selected={active === p}
                    onClick={() => select(p)}
                  >
                    <td className="select-col">
                      <input
                        type="checkbox"
                        aria-label={PROGRAMS_MESSAGES.selectProgram(p.name)}
                        checked={checkedPrograms.has(p.name)}
                        onClick={(e) => e.stopPropagation()}
                        onChange={() => toggleProgram(p.name)}
                      />
                    </td>
                    <td>
                      <button>
                        <ProgramIcon displayIcon={p.displayIcon} name={p.name} />
                        {p.name}
                      </button>
                    </td>
                    <td>{p.publisher ?? "—"}</td>
                    <td>{p.version ?? "—"}</td>
                    <td>{p.sizeBytes ? formatSize(p.sizeBytes) : "—"}</td>
                    <td>
                      {p.installDate?.split("-").reverse().join("/") ?? "—"}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          <p className="dim">
            {PROGRAMS_MESSAGES.filteredSummary(matches.length, programs.length)}
            {selectedCount > 0 && ` · ${PROGRAMS_MESSAGES.selectedCount(selectedCount)}`}
          </p>
        </>
      )}
      {wizard && (
        <Wizard
          program={wizard.program}
          kind={wizard.kind}
          close={() => setWizard(undefined)}
        />
      )}
      {batch && (
        <BatchDialog batch={batch} close={() => setBatch(null)} />
      )}
    </Screen>
  );
}

function BatchDialog({
  batch,
  close,
}: {
  batch: BatchState;
  close: () => void;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const dialog = ref.current!;
    dialog.showModal();
    return () => dialog.close();
  }, []);
  const running = batch.phase === "running";
  return (
    <dialog
      ref={ref}
      aria-label={PROGRAMS_MESSAGES.batchTitle(batch.total)}
      onCancel={(e) => {
        e.preventDefault();
        if (!running) close();
      }}
    >
      <h2>
        {running
          ? PROGRAMS_MESSAGES.batchTitle(batch.total)
          : PROGRAMS_MESSAGES.batchReportTitle}
      </h2>
      {running && (
        <p role="status" aria-live="polite">
          {PROGRAMS_MESSAGES.batchRunning(
            batch.done,
            batch.total,
            batch.current,
          )}
        </p>
      )}
      {batch.results.length > 0 && (
        <ul className="batch-results">
          {batch.results.map((result) => (
            <li key={result.name}>
              <strong>{result.name}</strong> —{" "}
              <span className={result.ok ? "ok" : "fail"}>
                {result.ok
                  ? PROGRAMS_MESSAGES.batchConfirmed
                  : PROGRAMS_MESSAGES.batchFailed(result.message)}
              </span>
            </li>
          ))}
        </ul>
      )}
      {running && <p className="dim">{PROGRAMS_MESSAGES.batchCancelBlocked}</p>}
      {!running && (
        <div className="dialog-buttons">
          <button className="btn primary" onClick={close}>
            {PROGRAMS_MESSAGES.batchClose}
          </button>
        </div>
      )}
    </dialog>
  );
}

type WizardPhase =
  | "confirm"
  | "snapshot"
  | "runningApps"
  | "forcedConfirm"
  | "running"
  | "scanning"
  | "results"
  | "error";

function Wizard({
  program,
  kind,
  close,
}: {
  program: InstalledProgram;
  kind: "preview" | "uninstall" | "forced";
  close: () => void;
}) {
  const preview = kind === "preview";
  const forced = kind === "forced";
  const ref = useRef<HTMLDialogElement>(null);
  const [phase, setPhase] = useState<WizardPhase>(
    preview ? "scanning" : "confirm",
  );
  const [items, setItems] = useState<Residual[]>([]);
  const [candidates, setCandidates] = useState<SnapshotCandidate[]>([]);
  const [filteredCount, setFilteredCount] = useState(0);
  const [analysisSource, setAnalysisSource] = useState<AnalysisSource | null>(
    null,
  );
  const [running, setRunning] = useState<RunningProcess[]>([]);
  const [snapshotId, setSnapshotId] = useState("");
  const [error, setError] = useState("");
  const [selected, setSelected] = useState<string[]>([]);
  const busy =
    phase === "snapshot" || phase === "running" || phase === "scanning";

  async function scanPreview() {
    setPhase("scanning");
    try {
      setItems(
        await detectResiduals(
          program.name,
          program.publisher,
          program.installLocation,
          true,
        ),
      );
      setPhase("results");
    } catch {
      setError(UNINSTALL_MESSAGES.residualsScanError);
      setPhase("error");
    }
  }

  useEffect(() => {
    const dialog = ref.current!;
    dialog.showModal();
    if (preview) void scanPreview();
    return () => dialog.close();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  async function runOfficial(): Promise<string | null> {
    const { inventory, capacity } = useWorkspace.getState();
    let failure: string | null = null;
    try {
      const result = await uninstallProgram(command(program)!);
      if (result.status !== "success")
        failure = result.failure
          ? UNINSTALL_FAILURE_MESSAGES[result.failure](result.exitCode)
          : UNINSTALL_MESSAGES.officialUnavailable;
      await Promise.all([inventory(), capacity()]);
      const current = useWorkspace.getState();
      if (
        !failure &&
        (current.error ||
          current.programs.some((p) => key(p.name) === key(program.name)))
      )
        failure = UNINSTALL_MESSAGES.registryUnconfirmed;
    } catch {
      failure = UNINSTALL_MESSAGES.uninstallStartError;
    }
    useLastOperation.getState().record({
      finishedAt: Date.now(),
      source: UNINSTALL_MESSAGES.uninstallSource(program.name),
      items: [
        {
          category: UNINSTALL_MESSAGES.officialCategory,
          path: program.name,
          status: failure ? "failed" : "deleted",
          freedBytes: 0,
          sizeBytes: 0,
          detail: failure || null,
        },
      ],
    });
    return failure;
  }

  async function completeAnalysis(snapId: string) {
    setPhase("scanning");
    try {
      const analysis = await completeUninstallAnalysis(
        snapId,
        program.name,
        program.publisher,
        program.installLocation,
      );
      const residuals = await detectResiduals(
        program.name,
        program.publisher,
        program.installLocation,
        false,
      );
      // Um caminho já coberto pelos resíduos (ex.: pasta InstallLocation) não
      // se repete na lista de candidatos da fotografia.
      const residualPaths = new Set(residuals.map((r) => r.path.toLowerCase()));
      setCandidates(
        analysis.candidates.filter(
          (c) => !residualPaths.has(c.path.toLowerCase()),
        ),
      );
      setFilteredCount(analysis.filteredCount);
      setAnalysisSource(analysis.source);
      setItems(residuals);
      setSelected([]);
      setPhase("results");
    } catch (err) {
      setError(
        errorCode(err) === "snapshotNotFound"
          ? UNINSTALL_MESSAGES.snapshotExpired
          : UNINSTALL_MESSAGES.residualsScanError,
      );
      setPhase("error");
    }
  }

  async function checkRunning(snapId: string) {
    let list: RunningProcess[] = [];
    try {
      list = await listRunningUnder(program.installLocation);
    } catch {
      list = [];
    }
    setRunning(list);
    if (list.length > 0) {
      setPhase("runningApps");
      return;
    }
    if (forced) {
      setPhase("forcedConfirm");
      return;
    }
    await completeAnalysis(snapId);
  }

  async function startUninstall() {
    setPhase("snapshot");
    setError("");
    let snapId = "";
    try {
      const snap = await beginUninstallSnapshot();
      snapId = snap.snapshotId;
      setSnapshotId(snapId);
    } catch {
      setError(UNINSTALL_MESSAGES.snapshotFailed);
      setPhase("error");
      return;
    }
    if (!forced) {
      setPhase("running");
      const failure = await runOfficial();
      if (failure) {
        setError(failure);
        setPhase("error");
        return;
      }
    }
    await checkRunning(snapId);
  }

  function continueAfterRunning() {
    if (forced) setPhase("forcedConfirm");
    else void completeAnalysis(snapshotId);
  }

  function toggleSelected(path: string) {
    setSelected((prev) =>
      prev.includes(path) ? prev.filter((p) => p !== path) : [...prev, path],
    );
  }

  function review() {
    const plan = useDeletionPlan.getState();
    const chosenResiduals = items.filter(
      (x) => x.removable && selected.includes(x.path),
    );
    const chosenCandidates = candidates.filter((c) => selected.includes(c.path));
    const planItems: PlanItem[] = [
      ...chosenResiduals.map((x): PlanItem => {
        const target = x.registry ?? null;
        const shortcut =
          x.residualType === "startMenuShortcut" ||
          x.residualType === "desktopShortcut";
        return {
          path: x.path,
          kind: shortcut ? "file" : "directory",
          sizeBytes: x.sizeBytes,
          protected: false,
          excluded: false,
          registry: target !== null,
          registryTarget: target,
          requiresAdmin: x.requiresAdmin,
          categoryId: x.residualType,
          categoryLabel: RESIDUAL_TYPE_LABELS[x.residualType],
        };
      }),
      ...chosenCandidates.map((c): PlanItem => {
        const target: RegistryTarget | null =
          c.kind === "registryKey"
            ? { kind: "key", path: c.keyPath ?? c.path }
            : c.kind === "registryValue" && c.keyPath && c.valueName
              ? { kind: "value", key: c.keyPath, name: c.valueName }
              : null;
        return {
          path: c.path,
          kind: c.kind === "folder" ? "directory" : "file",
          sizeBytes: c.sizeBytes,
          protected: false,
          excluded: false,
          registry: target !== null,
          registryTarget: target,
          requiresAdmin: c.requiresAdmin || c.manualOnly,
          categoryId: `snapshot:${c.group}`,
          categoryLabel: SNAPSHOT_GROUP_LABELS[c.group],
        };
      }),
    ];
    plan.setCandidates(planItems);
    plan.openDialog(UNINSTALL_MESSAGES.residualsContextTitle(program.name));
    close();
  }

  const selectedResidualCount = items.filter(
    (x) => x.removable && selected.includes(x.path),
  ).length;
  const selectedCandidateCount = candidates.filter((c) =>
    selected.includes(c.path),
  ).length;
  const selectedTotal = selectedResidualCount + selectedCandidateCount;

  return (
    <dialog
      ref={ref}
      aria-label={program.name}
      onCancel={(e) => {
        e.preventDefault();
        if (!busy) close();
      }}
    >
      <h2>{program.name}</h2>
      {phase === "confirm" && (
        <>
          <p>
            {forced
              ? UNINSTALL_MESSAGES.forcedConfirmNote
              : isDemo
                ? UNINSTALL_MESSAGES.demoUninstallNote
                : UNINSTALL_MESSAGES.realUninstallNote}
          </p>
          {command(program) && (
            <p className="path dim">{command(program)}</p>
          )}
          {!forced && !program.uninstallString && (
            <p className="fail">
              {UNINSTALL_MESSAGES.silentUninstallWarning}
            </p>
          )}
        </>
      )}
      {busy && (
        <p role="status" aria-live="polite">
          {phase === "snapshot"
            ? UNINSTALL_MESSAGES.snapshotBefore
            : phase === "running"
              ? UNINSTALL_MESSAGES.uninstalling
              : phase === "scanning" && preview
                ? UNINSTALL_MESSAGES.findingResiduals
                : UNINSTALL_MESSAGES.snapshotAfter}
        </p>
      )}
      {phase === "runningApps" && (
        <>
          <h3>{UNINSTALL_MESSAGES.runningAppsTitle}</h3>
          <p>{UNINSTALL_MESSAGES.runningAppsNote}</p>
          <ul className="batch-results">
            {running.map((process) => (
              <li key={process.pid}>
                <strong>{process.name}</strong> (PID {process.pid})
                {process.path && <small className="path"> — {process.path}</small>}
              </li>
            ))}
          </ul>
        </>
      )}
      {phase === "forcedConfirm" && (
        <>
          <h3>{UNINSTALL_MESSAGES.forcedConfirmationTitle}</h3>
          <p>{UNINSTALL_MESSAGES.forcedConfirmationBody}</p>
        </>
      )}
      {error && (
        <p className="fail" role="alert">
          {error}
        </p>
      )}
      {phase === "results" && (
        <>
          <p>
            {preview
              ? UNINSTALL_MESSAGES.installedPreviewNote
              : forced
                ? UNINSTALL_MESSAGES.forcedResultsNote
                : UNINSTALL_MESSAGES.uninstalledNote}
          </p>
          {!preview && analysisSource && (
            <p className="dim">
              {analysisSource === "traced"
                ? UNINSTALL_MESSAGES.snapshotSourceTraced
                : UNINSTALL_MESSAGES.snapshotSourceSnapshot}
            </p>
          )}
          {!items.length && !candidates.length && (
            <p>{UNINSTALL_MESSAGES.noResiduals}</p>
          )}
          {items.length > 0 && (
            <section>
              <h4>{UNINSTALL_MESSAGES.residualsSectionTitle}</h4>
              {items.map((x) => (
                <label className="residue" key={x.path}>
                  {!preview && (
                    <input
                      type="checkbox"
                      disabled={!x.removable}
                      checked={selected.includes(x.path)}
                      onChange={() => toggleSelected(x.path)}
                    />
                  )}
                  <span>
                    {RESIDUAL_TYPE_LABELS[x.residualType]}
                    {x.sizeBytes > 0 && ` · ${formatSize(x.sizeBytes)}`}
                    <small>
                      {x.path}
                      {x.requiresAdmin && (
                        <> · {UNINSTALL_MESSAGES.adminBadgeNote}</>
                      )}
                      {!x.removable && (
                        <> · {UNINSTALL_MESSAGES.consultOnlyNote}</>
                      )}
                    </small>
                  </span>
                </label>
              ))}
            </section>
          )}
          {candidates.length > 0 && (
            <section>
              {(["probably", "related"] as const).map((group) => {
                const list = candidates.filter((c) => c.group === group);
                if (!list.length) return null;
                return (
                  <div key={group} className="snapshot-group">
                    <h4>{SNAPSHOT_GROUP_LABELS[group]}</h4>
                    {list.map((c) => (
                      <label className="residue" key={c.path}>
                        <input
                          type="checkbox"
                          checked={selected.includes(c.path)}
                          onChange={() => toggleSelected(c.path)}
                        />
                        <span>
                          {SNAPSHOT_KIND_LABELS[c.kind]}
                          {c.sizeBytes > 0 && ` · ${formatSize(c.sizeBytes)}`}
                          <small>
                            {c.path}
                            {c.requiresAdmin && (
                              <> · {UNINSTALL_MESSAGES.snapshotAdminBadge}</>
                            )}
                            {c.manualOnly && (
                              <> · {UNINSTALL_MESSAGES.snapshotManualBadge}</>
                            )}
                          </small>
                        </span>
                      </label>
                    ))}
                  </div>
                );
              })}
              {filteredCount > 0 && (
                <p className="dim">
                  {UNINSTALL_MESSAGES.snapshotFilteredNote(filteredCount)}
                </p>
              )}
            </section>
          )}
        </>
      )}
      {!busy && (
        <div className="dialog-buttons">
          <button className="btn" onClick={close}>
            {phase === "confirm"
              ? UNINSTALL_MESSAGES.cancelButton
              : UNINSTALL_MESSAGES.closeButton}
          </button>
          {phase === "confirm" && (
            <button className="btn danger" onClick={() => void startUninstall()}>
              {forced
                ? UNINSTALL_MESSAGES.forcedConfirmButton
                : UNINSTALL_MESSAGES.confirmUninstallButton}
            </button>
          )}
          {phase === "runningApps" && (
            <>
              <button
                className="btn"
                onClick={() => void checkRunning(snapshotId)}
              >
                {UNINSTALL_MESSAGES.runningAppsRecheck}
              </button>
              <button className="btn primary" onClick={continueAfterRunning}>
                {UNINSTALL_MESSAGES.runningAppsContinue}
              </button>
            </>
          )}
          {phase === "forcedConfirm" && (
            <button
              className="btn primary"
              onClick={() => void completeAnalysis(snapshotId)}
            >
              {UNINSTALL_MESSAGES.forcedConfirmationButton}
            </button>
          )}
          {phase === "results" && !preview && selectedTotal > 0 && (
            <button className="btn primary" onClick={review}>
              {UNINSTALL_MESSAGES.reviewButton} ({selectedTotal})
            </button>
          )}
        </div>
      )}
    </dialog>
  );
}
