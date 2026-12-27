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
            Espaço recuperável
          </div>
          <div className="amount" aria-live="polite">
            {done ? (
              <>
                {value} <span>{unit}</span>
              </>
            ) : scanning ? (
              "A analisar…"
            ) : (
              "—"
            )}
          </div>
          <p>
            {done
              ? `${formatCount(files)} ficheiros em ${categories.length} categorias${reports.some((x) => x.error) ? " · análise parcial" : ""}`
              : status === "error"
                ? "A análise falhou. Tenta novamente."
                : "Análise de temporários e caches do sistema"}
          </p>
          <div className="actions">
            {done && (
              <button
                className="btn primary"
                onClick={() => navigate("sistema")}
              >
                <BrushCleaning />
                Rever limpeza
              </button>
            )}
            <button
              className={`btn ${done ? "" : "primary"}`}
              disabled={scanning}
              onClick={() => refresh()}
            >
              <RefreshCw className={scanning ? "spin" : ""} />
              {scanning
                ? "A analisar…"
                : done
                  ? "Analisar novamente"
                  : "Analisar sistema"}
            </button>
          </div>
        </div>
      </section>
      <div className="between section-title">
        <h2>Ferramentas</h2>
        {analyzedAt && (
          <small>
            <Clock3 />
            Última análise:{" "}
            {new Date(analyzedAt).toLocaleTimeString("pt-PT", {
              hour: "2-digit",
              minute: "2-digit",
            })}
          </small>
        )}
      </div>
      <div className="cards">
        {(
          [
            [
              "programas",
              error
                ? "Gerir programas"
                : `${programs.length} programas instalados`,
              "Gerir programas",
            ],
            [
              "sistema",
              done
                ? `${formatSize(total)} a recuperar`
                : "Temporários e caches",
              "Ver categorias",
            ],
            [
              "disco",
              disk ? `${formatSize(disk.freeBytes)} livres` : "Explorar pastas",
              "Explorar disco",
            ],
            ["developer", "Caches e compilações", "Analisar caches"],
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
            <h2>Armazenamento</h2>
            <button
              className="icon"
              title="Explorar disco"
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
                <small>utilizado</small>
              </div>
              <div className="legend">
                <b>
                  <HardDrive />
                  Disco local ({disk.root.slice(0, 2)})
                </b>
                <p>
                  Utilizado <strong>{formatSize(used)}</strong>
                </p>
                <p>
                  Livre <strong>{formatSize(disk.freeBytes)}</strong>
                </p>
                <p>
                  Total <strong>{formatSize(disk.totalBytes)}</strong>
                </p>
              </div>
            </div>
          ) : (
            <p className="dim">Capacidade indisponível.</p>
          )}
        </section>
        <section className="panel activity">
          <div className="between">
            <h2>Atividade recente</h2>
            <button className="text" onClick={() => navigate("relatorio")}>
              Ver tudo <ArrowRight />
            </button>
          </div>
          {!history.length && (
            <p className="dim">Ainda não há operações nesta sessão.</p>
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
                    ? "Com falhas"
                    : uninstall
                      ? "Concluída"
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
