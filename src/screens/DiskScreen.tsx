import { useState, useEffect, useMemo, useRef } from "react";
import {
  FolderOpen,
  HardDrive,
  Folder,
  File,
  ChevronRight,
  RefreshCw,
} from "lucide-react";
import { open } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { Screen } from "../components/Screen";
import {
  analyzeDisk,
  cancelDiskScan,
  compareDiskScans,
  isDemo,
  listDiskScans,
  type DiskComparison,
  type DiskReport,
  type DiskScanMeta,
  type ScannedItem,
  type TypeUsage,
} from "../api";
import { useWorkspace } from "../state/workspace";
import { useDeletionPlan, type PlanItem } from "../state/cleanup";
import { useCurrentView } from "../state/useCurrentView";
import { formatSize, formatCount, formatDateTime } from "../lib/format";
import { DELETE_DIALOG_MESSAGES, DISK_MESSAGES } from "../i18n/messages";

const name = (item: ScannedItem) => item.path.split("\\").pop();
const parentFolder = (path: string) => {
  const trimmed = path.replace(/\\+$/, "");
  const idx = trimmed.lastIndexOf("\\");
  return idx > 0 ? path.slice(0, idx) : path.slice(0, 3);
};
const needsAdminPath = (path: string) =>
  path.toLowerCase().replace(/\//g, "\\").startsWith("c:\\windows\\");
const itemSelectable = (item: ScannedItem) => !item.protected && !item.excluded;
const itemTitle = (item: ScannedItem) =>
  item.protected
    ? DELETE_DIALOG_MESSAGES.protectedReason
    : item.excluded
      ? DELETE_DIALOG_MESSAGES.excludedReason
      : DISK_MESSAGES.selectItem(item.path);
const colors = [
  "#51e6bb",
  "#83adff",
  "#b59aff",
  "#ffbd87",
  "#ff95b8",
  "#66dcee",
  "#e9dc75",
];
function tiles(
  items: ScannedItem[],
  x = 0,
  y = 0,
  w = 100,
  h = 100,
): {
  item: ScannedItem;
  left: string;
  top: string;
  width: string;
  height: string;
}[] {
  if (!items.length) return [];
  if (items.length === 1)
    return [
      {
        item: items[0],
        left: x + "%",
        top: y + "%",
        width: w + "%",
        height: h + "%",
      },
    ];
  const total = items.reduce((a, x) => a + x.sizeBytes, 0);
  let index = 1,
    sum = items[0].sizeBytes;
  while (
    index < items.length - 1 &&
    sum + items[index].sizeBytes / 2 < total / 2
  )
    sum += items[index++].sizeBytes;
  const p = sum / total;
  const first = items.slice(0, index),
    second = items.slice(index);
  return w * 2.6 > h
    ? [
        ...tiles(first, x, y, w * p, h),
        ...tiles(second, x + w * p, y, w * (1 - p), h),
      ]
    : [
        ...tiles(first, x, y, w, h * p),
        ...tiles(second, x, y + h * p, w, h * (1 - p)),
      ];
}
export function DiskScreen() {
  const disk = useWorkspace((s) => s.disk);
  const navigate = useCurrentView((s) => s.setCurrent);
  const [report, setReport] = useState<DiskReport>();
  const [trail, setTrail] = useState<string[]>([]);
  const [loading, setLoading] = useState("");
  const [error, setError] = useState("");
  const section = useCurrentView((s) => s.section);
  const files = section === "files";
  const types = section === "types";
  const compare = section === "compare";
  const [selected, setSelected] = useState("");
  useEffect(() => setSelected(""), [files]);
  const seq = useRef(0);
  async function scan(paths: string[]) {
    const path = paths[paths.length - 1];
    const id = ++seq.current;
    setLoading(path);
    setError("");
    try {
      const result = await analyzeDisk(path);
      if (seq.current === id) {
        setReport(result);
        setTrail(paths);
        setSelected("");
      }
    } catch {
      if (seq.current === id) setError(DISK_MESSAGES.scanError);
    } finally {
      if (seq.current === id) setLoading("");
    }
  }
  function cancel() {
    seq.current++;
    void cancelDiskScan().catch(() =>
      setError(DISK_MESSAGES.cancelError),
    );
    setLoading("");
  }
  useEffect(() => {
    if (isDemo) void scan(["C:\\"]);
    return () => {
      seq.current++;
      void cancelDiskScan();
    };
  }, []);
  async function choose() {
    try {
      const path = isDemo ? "C:\\Users" : await open({ directory: true });
      if (path) void scan([path]);
    } catch {
      setError(DISK_MESSAGES.openFolderError);
    }
  }
  function explore(item: ScannedItem) {
    if (item.kind === "directory") void scan([...trail, item.path]);
    else setSelected(item.path);
  }
  const list = (files ? report?.largest : report?.items) ?? [];
  const checked = useDeletionPlan((s) => s.checked);
  const toggleItem = useDeletionPlan((s) => s.toggleItem);
  const setCandidates = useDeletionPlan((s) => s.setCandidates);
  const openDialog = useDeletionPlan((s) => s.openDialog);
  const dialogOpen = useDeletionPlan((s) => s.dialogOpen);

  // Selecção para limpeza no mapa / maiores ficheiros: nunca pré-selecionada,
  // nunca inclui a raiz analisada (só filhos ou ficheiros dentro dele).
  const planItems = useMemo<PlanItem[]>(() => {
    if (types || compare || !report) return [];
    return list.map((item) => {
      const parent = parentFolder(item.path);
      return {
        path: item.path,
        kind: item.kind,
        sizeBytes: item.sizeBytes,
        protected: item.protected ?? false,
        excluded: item.excluded ?? false,
        requiresAdmin: needsAdminPath(item.path),
        categoryId: parent,
        categoryLabel: parent,
      };
    });
  }, [report, files, types, compare]);
  useEffect(() => {
    setCandidates(planItems, false);
  }, [planItems, setCandidates]);
  useEffect(
    () =>
      useDeletionPlan.subscribe((current, previous) => {
        if (
          previous.dialogOpen &&
          previous.phase === "done" &&
          !current.dialogOpen &&
          trail.length
        )
          void scan(trail);
      }),
    [trail],
  );

  const selectedPaths = planItems
    .map((item) => item.path)
    .filter((path) => checked.has(path));
  const selectedSize = planItems
    .filter((item) => checked.has(item.path))
    .reduce((sum, item) => sum + item.sizeBytes, 0);
  const canClean =
    !types && !compare && list.length > 0 && !loading && !dialogOpen;
  return (
    <Screen id="disco">
      <div className="actions">
        <button
          className="btn primary"
          disabled={!!loading || !disk}
          onClick={() => disk && scan([disk.root])}
        >
          <HardDrive />
          {DISK_MESSAGES.analyzeDiskButton(disk?.root.slice(0, 2) ?? "C:")}
        </button>
        <button className="btn" disabled={!!loading} onClick={choose}>
          <FolderOpen />
          {DISK_MESSAGES.chooseFolderButton}
        </button>
        <button className="text" onClick={() => navigate("sistema")}>
          {DISK_MESSAGES.reviewCleanupButton} <ChevronRight />
        </button>
      </div>
      {error && (
        <p role="alert" className="fail">
          {error}
        </p>
      )}
      {compare ? (
        <ComparePanel />
      ) : loading ? (
        <div className="panel between">
          <p role="status">
            <RefreshCw className="spin" /> {DISK_MESSAGES.analyzingPath(loading)}
          </p>
          <button className="btn" onClick={cancel}>
            {DISK_MESSAGES.cancelButton}
          </button>
        </div>
      ) : !report ? (
        <p className="panel">
          {DISK_MESSAGES.idleIntro}
        </p>
      ) : (
        <>
          <div className="actions trail">
            {trail.map((path, i) => (
              <button
                key={path}
                className="text"
                onClick={() => scan(trail.slice(0, i + 1))}
              >
                {i ? path.split("\\").pop() : path}
                <ChevronRight />
              </button>
            ))}
            <span>
              {formatSize(report.totalBytes)} · {formatCount(report.fileCount)}{" "}
              {DISK_MESSAGES.filesCountSuffix}
            </span>
          </div>
          <div className="disk-meta">
            <span className="dev-chip">
              {DISK_MESSAGES.backendLabels[report.backend]}
            </span>
            <span className="dim">
              {DISK_MESSAGES.cacheNote(report.cacheHits, report.cacheMisses)}
            </span>
          </div>
          {!!(report.skipped || report.omitted) && (
            <p className="dim">
              {DISK_MESSAGES.skippedSummary(report.skipped, report.omitted)}
            </p>
          )}
          {types ? (
            <TypesPanel usage={report.byType} />
          ) : list.length === 0 ? (
            <p className="panel">{DISK_MESSAGES.noVisibleItems}</p>
          ) : (
            <>
              {list[0].sizeBytes > 0 && (
                <div className="treemap">
                  {tiles(list.slice(0, 32).filter((x) => x.sizeBytes)).map(
                    ({ item, ...style }, i) => (
                      <div
                        key={item.path}
                        className="treemap-tile"
                        style={{
                          ...style,
                          background: colors[i % colors.length],
                        }}
                      >
                        <label
                          className="treemap-check"
                          title={itemTitle(item)}
                        >
                          <input
                            type="checkbox"
                            disabled={!itemSelectable(item)}
                            checked={checked.has(item.path)}
                            onChange={() => toggleItem(item.path)}
                            aria-label={itemTitle(item)}
                          />
                        </label>
                        <button
                          className="treemap-open"
                          title={item.path + " · " + formatSize(item.sizeBytes)}
                          onClick={() => explore(item)}
                        >
                          <b>{name(item)}</b> {formatSize(item.sizeBytes)}
                        </button>
                      </div>
                    ),
                  )}
                </div>
              )}
              {selected && (
                <div className="panel between">
                  <span className="path">{selected}</span>
                  {!isDemo && (
                    <button
                      className="btn"
                      onClick={() =>
                        revealItemInDir(selected).catch(() =>
                          setError(DISK_MESSAGES.explorerOpenError),
                        )
                      }
                    >
                      {DISK_MESSAGES.showInExplorerButton}
                    </button>
                  )}
                </div>
              )}
              <div className="panel rows">
                {list.map((item) => (
                  <div className="disk-row-item" key={item.path}>
                    <label
                      className="disk-row-check"
                      title={itemTitle(item)}
                    >
                      <input
                        type="checkbox"
                        disabled={!itemSelectable(item)}
                        checked={checked.has(item.path)}
                        onChange={() => toggleItem(item.path)}
                        aria-label={itemTitle(item)}
                      />
                    </label>
                    <button
                      className="disk-row"
                      onClick={() => explore(item)}
                    >
                      {item.kind === "file" ? <File /> : <Folder />}
                      <span>{files ? item.path : name(item)}</span>
                      <meter
                        value={item.sizeBytes}
                        max={report.totalBytes || 1}
                      />
                      {formatSize(item.sizeBytes)}
                      <ChevronRight />
                    </button>
                  </div>
                ))}
              </div>
            </>
          )}
          {canClean && (
            <div className="clean-selection">
              <p role="status">
                {DISK_MESSAGES.cleanSelectionSummary(
                  selectedPaths.length,
                  formatSize(selectedSize),
                )}
              </p>
              <button
                className="btn primary"
                disabled={!selectedPaths.length}
                onClick={() =>
                  openDialog(DISK_MESSAGES.cleanContextTitle(trail[trail.length - 1]))
                }
              >
                {DISK_MESSAGES.cleanSelectedButton(selectedPaths.length)}
              </button>
            </div>
          )}
        </>
      )}
    </Screen>
  );
}

// M4.3 — agregação por tipo de ficheiro a partir do mesmo varrimento.
function TypesPanel({ usage }: { usage: TypeUsage[] }) {
  const max = usage[0]?.bytes || 1;
  return (
    <section className="panel ranking">
      <header className="between">
        <h3>{DISK_MESSAGES.typesTitle}</h3>
        <strong>{formatSize(usage.reduce((s, u) => s + u.bytes, 0))}</strong>
      </header>
      <p className="dim">{DISK_MESSAGES.typesIntro}</p>
      {!usage.length ? (
        <p className="dim">{DISK_MESSAGES.typesEmpty}</p>
      ) : (
        <ul className="type-rows">
          {usage.map((entry) => (
            <li className="type-row" key={entry.category}>
              <span>{DISK_MESSAGES.typeLabels[entry.category]}</span>
              <span className="dim type-count">
                {DISK_MESSAGES.typeFilesLabel(entry.fileCount)}
              </span>
              <meter value={entry.bytes} max={max} />
              <strong>{formatSize(entry.bytes)}</strong>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

// M4.2 — comparar dois resumos de varrimento guardados.
const signedSize = (bytes: number) =>
  `${bytes > 0 ? "+" : bytes < 0 ? "-" : ""}${formatSize(Math.abs(bytes))}`;
const scanLabel = (scan: DiskScanMeta) =>
  DISK_MESSAGES.scanOptionLabel(
    scan.root,
    formatDateTime(scan.scannedAtMs),
    formatSize(scan.totalBytes),
  );

function ComparePanel() {
  const [scans, setScans] = useState<DiskScanMeta[]>([]);
  const [fromId, setFromId] = useState("");
  const [toId, setToId] = useState("");
  const [comparison, setComparison] = useState<DiskComparison | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");

  async function load() {
    setLoading(true);
    setError("");
    try {
      const list = await listDiskScans();
      setScans(list);
      if (list.length >= 2) {
        const from = list[list.length - 1].id;
        const to = list[0].id;
        setFromId(from);
        setToId(to);
        setComparison(await compareDiskScans(from, to));
      } else {
        setComparison(null);
      }
    } catch {
      setError(DISK_MESSAGES.compareError);
    } finally {
      setLoading(false);
    }
  }

  async function compare() {
    if (!fromId || !toId) return;
    setLoading(true);
    setError("");
    try {
      setComparison(await compareDiskScans(fromId, toId));
    } catch {
      setError(DISK_MESSAGES.compareError);
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => {
    void load();
  }, []);

  return (
    <>
      <div className="panel ranking">
        <header>
          <h3>{DISK_MESSAGES.compareTitle}</h3>
        </header>
        <p className="dim">{DISK_MESSAGES.compareIntro}</p>
        {loading && <p role="status">{DISK_MESSAGES.compareLoading}</p>}
        {error && (
          <p role="alert" className="fail">
            {error}
          </p>
        )}
        {!loading && scans.length < 2 ? (
          <p className="dim">
            {scans.length === 0
              ? DISK_MESSAGES.compareEmpty
              : DISK_MESSAGES.compareNeedTwo}
          </p>
        ) : (
          <div className="compare-controls">
            <label>
              {DISK_MESSAGES.compareSelectFrom}
              <select
                value={fromId}
                onChange={(e) => setFromId(e.target.value)}
              >
                {scans.map((scan) => (
                  <option key={scan.id} value={scan.id}>
                    {scanLabel(scan)}
                  </option>
                ))}
              </select>
            </label>
            <label>
              {DISK_MESSAGES.compareSelectTo}
              <select value={toId} onChange={(e) => setToId(e.target.value)}>
                {scans.map((scan) => (
                  <option key={scan.id} value={scan.id}>
                    {scanLabel(scan)}
                  </option>
                ))}
              </select>
            </label>
            <button
              className="btn primary"
              disabled={loading || !fromId || !toId}
              onClick={() => void compare()}
            >
              <RefreshCw />
              {DISK_MESSAGES.compareButton}
            </button>
          </div>
        )}
      </div>
      {comparison && (
        <section className="panel ranking">
          <header className="between">
            <strong>{DISK_MESSAGES.compareTotal(signedSize(comparison.totalDeltaBytes))}</strong>
            <strong>{DISK_MESSAGES.compareFilesDelta(comparison.fileCountDelta)}</strong>
          </header>
          <h4 className="dev-subtitle">{DISK_MESSAGES.compareFoldersTitle}</h4>
          {comparison.folders.length === 0 ? (
            <p className="dim">{DISK_MESSAGES.compareNoChanges}</p>
          ) : (
            <ComparisonTable rows={comparison.folders} />
          )}
          <h4 className="dev-subtitle">{DISK_MESSAGES.compareFilesTitle}</h4>
          {comparison.grownFiles.length === 0 ? (
            <p className="dim">{DISK_MESSAGES.compareNoChanges}</p>
          ) : (
            <ComparisonTable rows={comparison.grownFiles} />
          )}
        </section>
      )}
    </>
  );
}

function ComparisonTable({
  rows,
}: {
  rows: { path: string; fromBytes: number; toBytes: number; deltaBytes: number }[];
}) {
  return (
    <table className="compare-table">
      <thead>
        <tr>
          <th>{DISK_MESSAGES.compareColumns.item}</th>
          <th>{DISK_MESSAGES.compareColumns.from}</th>
          <th>{DISK_MESSAGES.compareColumns.to}</th>
          <th>{DISK_MESSAGES.compareColumns.delta}</th>
        </tr>
      </thead>
      <tbody>
        {rows.map((row) => (
          <tr key={row.path}>
            <td className="path">{row.path}</td>
            <td>{formatSize(row.fromBytes)}</td>
            <td>{formatSize(row.toBytes)}</td>
            <td className={row.deltaBytes > 0 ? "delta-up" : "delta-down"}>
              {signedSize(row.deltaBytes)}
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
