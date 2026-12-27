import {
  ArrowRight,
  ArrowUpRight,
  BrushCleaning,
  PackageMinus,
  SquareTerminal,
  RefreshCw,
  Sparkles,
  HardDrive,
  Clock3,
} from "lucide-react";
import { Wave } from "../components/Wave";
import { useSystemCleanAnalysis } from "../state/cleanup";
import { useLastOperation } from "../state/lastOperation";
import { useCurrentView } from "../state/useCurrentView";
import { refresh, useWorkspace } from "../state/workspace";
import { formatSize, formatCount, formatDateTime } from "../lib/format";
import { summarizeOperation } from "../lib/report";
import { VIEWS } from "../state/navigation";
import { DASHBOARD_MESSAGES } from "../i18n/messages";

export function DashboardScreen() {
  const { reports, status, analyzedAt } = useSystemCleanAnalysis();
  const { disk, programs, error } = useWorkspace();
  const navigate = useCurrentView((s) => s.setCurrent);
  const { history, select } = useLastOperation();
  const categories = reports.filter((r) => r.items.some((i) => !i.protected));
  const total = categories
    .flatMap((c) => c.items)
    .reduce((a, x) => a + (x.protected ? 0 : x.sizeBytes), 0);
  const files = categories.reduce((a, x) => a + x.fileCount, 0);
  const [value, unit] = formatSize(total).split(" ");
  const scanning = status === "analyzing";
  const done = status === "done";
  const used = disk ? disk.totalBytes - disk.freeBytes : 0;
  const percent = disk ? Math.round((100 * used) / disk.totalBytes) : 0;
  return (
    <div className="dashboard">
      <section className="hero">
        <Wave />
        <div className="hero-content">
          <div className="eyebrow">
            <Sparkles />
            {DASHBOARD_MESSAGES.eyebrow}
          </div>
          <div className="amount" aria-live="polite">
            {done ? (
              <>
                {value} <span>{unit}</span>
              </>
            ) : scanning ? (
              DASHBOARD_MESSAGES.analyzingShort
            ) : (
              "—"
            )}
          </div>
          <p>
            {done
              ? DASHBOARD_MESSAGES.filesInCategories(
                  formatCount(files),
                  categories.length,
                  reports.some((x) => x.error),
                )
              : status === "error"
                ? DASHBOARD_MESSAGES.analysisFailed
                : DASHBOARD_MESSAGES.idleSummary}
          </p>
          <div className="actions">
            {done && (
              <button
                className="btn primary"
                onClick={() => navigate("sistema")}
              >
                <BrushCleaning />
                {DASHBOARD_MESSAGES.reviewCleanup}
              </button>
            )}
            <button
              className={`btn ${done ? "" : "primary"}`}
              disabled={scanning}
              onClick={() => refresh()}
            >
              <RefreshCw className={scanning ? "spin" : ""} />
              {scanning
                ? DASHBOARD_MESSAGES.analyzingSystem
                : done
                  ? DASHBOARD_MESSAGES.analyzeNew
                  : DASHBOARD_MESSAGES.analyzeSystem}
            </button>
          </div>
        </div>
      </section>
      <div className="between section-title">
        <h2>{DASHBOARD_MESSAGES.toolsTitle}</h2>
        {analyzedAt && (
          <small>
            <Clock3 />
            {DASHBOARD_MESSAGES.lastAnalysisAt(
              new Date(analyzedAt).toLocaleTimeString("pt-PT", {
                hour: "2-digit",
                minute: "2-digit",
              }),
            )}
          </small>
        )}
      </div>
      <div className="cards">
        {(
          [
            [
              "programas",
              error
                ? DASHBOARD_MESSAGES.programsManage
                : DASHBOARD_MESSAGES.programsCount(programs.length),
              DASHBOARD_MESSAGES.programsManage,
            ],
            [
              "sistema",
              done
                ? DASHBOARD_MESSAGES.toRecover(formatSize(total))
                : DASHBOARD_MESSAGES.tempAndCaches,
              DASHBOARD_MESSAGES.viewCategories,
            ],
            [
              "disco",
              disk
                ? DASHBOARD_MESSAGES.freeSpace(formatSize(disk.freeBytes))
                : DASHBOARD_MESSAGES.exploreFolders,
              DASHBOARD_MESSAGES.exploreDiskAction,
            ],
            [
              "developer",
              DASHBOARD_MESSAGES.cachesAndBuilds,
              DASHBOARD_MESSAGES.analyzeCaches,
            ],
          ] as const
        ).map(([id, caption, action]) => (
          <button
            key={id}
            className={`panel card ${id}`}
            onClick={() => navigate(id)}
          >
            <img src={`/${id}.svg`} alt="" />
            <h3>{VIEWS[id].label}</h3>
            <p>{caption}</p>
            <span>
              {action}
              <ArrowRight />
            </span>
          </button>
        ))}
      </div>
      <div className="bottom">
        <section className="panel storage">
          <div className="between">
            <h2>{DASHBOARD_MESSAGES.storageTitle}</h2>
            <button
              className="icon"
              title={DASHBOARD_MESSAGES.exploreDisk}
              onClick={() => navigate("disco")}
            >
              <ArrowUpRight />
            </button>
          </div>
          {disk ? (
            <div className="drive">
              <div className="ring">
                <svg viewBox="0 0 120 120">
                  <circle cx="60" cy="60" r="52" />
                  <circle
                    cx="60"
                    cy="60"
                    r="52"
                    pathLength="100"
                    strokeDasharray={`${percent} 100`}
                  />
                </svg>
                <strong>{percent}%</strong>
                <small>{DASHBOARD_MESSAGES.usedLabel}</small>
              </div>
              <div className="legend">
                <b>
                  <HardDrive />
                  {DASHBOARD_MESSAGES.driveLabel(disk.root.slice(0, 2))}
                </b>
                <p>
                  {DASHBOARD_MESSAGES.usedWord}{" "}
                  <strong>{formatSize(used)}</strong>
                </p>
                <p>
                  {DASHBOARD_MESSAGES.freeWord}{" "}
                  <strong>{formatSize(disk.freeBytes)}</strong>
                </p>
                <p>
                  {DASHBOARD_MESSAGES.totalWord}{" "}
                  <strong>{formatSize(disk.totalBytes)}</strong>
                </p>
              </div>
            </div>
          ) : (
            <p className="dim">{DASHBOARD_MESSAGES.capacityUnavailable}</p>
          )}
        </section>
        <section className="panel activity">
          <div className="between">
            <h2>{DASHBOARD_MESSAGES.recentActivityTitle}</h2>
            <button className="text" onClick={() => navigate("relatorio")}>
              {DASHBOARD_MESSAGES.viewAll} <ArrowRight />
            </button>
          </div>
          {!history.length && (
            <p className="dim">{DASHBOARD_MESSAGES.noSessionOperations}</p>
          )}
          {history.slice(0, 3).map((op) => {
            const summary = summarizeOperation(op)!;
            const uninstall = op.source.startsWith("Desinstala");
            const Icon = uninstall
              ? PackageMinus
              : op.source.includes("Developer")
                ? SquareTerminal
                : BrushCleaning;
            return (
              <button
                className="recent"
                key={op.finishedAt}
                onClick={() => {
                  select(op);
                  navigate("relatorio");
                }}
              >
                <Icon />
                <div>
                  {op.source}
                  <small>{formatDateTime(op.finishedAt)}</small>
                </div>
                <strong>
                  {summary.failedCount
                    ? DASHBOARD_MESSAGES.withFailures
                    : uninstall
                      ? DASHBOARD_MESSAGES.completedShort
                      : formatSize(summary.freedBytes)}
                </strong>
              </button>
            );
          })}
        </section>
      </div>
    </div>
  );
}
