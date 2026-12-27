import { useCurrentView } from "../state/useCurrentView";
import { useState, useEffect, useRef } from "react";
import { ArrowUpDown, PackageMinus, RefreshCw, Search } from "lucide-react";
import {
  detectResiduals,
  uninstallProgram,
  type InstalledProgram,
  type Residual,
  isDemo,
} from "../api";
import { Screen } from "../components/Screen";
import { useWorkspace } from "../state/workspace";
import { useLastOperation } from "../state/lastOperation";
import { useDeletionPlan } from "../state/cleanup";
import {
  RESIDUAL_TYPE_LABELS,
  UNINSTALL_FAILURE_MESSAGES,
  PROGRAMS_MESSAGES,
} from "../i18n/messages";
import { formatSize } from "../lib/format";

const columns = {
  name: "Nome",
  publisher: "Editora",
  version: "Versão",
  sizeBytes: "Tamanho est.",
  installDate: "Instalação",
};
type SortKey = keyof typeof columns;
const keys = Object.keys(columns) as SortKey[];
const key = (value: string) =>
  value
    .toLowerCase()
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "");
const command = (app: InstalledProgram) =>
  app.uninstallString ?? app.quietUninstallString;
export function ProgramsScreen() {
  const { programs, inventory, error, loading } = useWorkspace();
  const [query, setQuery] = useState("");
  const {section, setCurrent} = useCurrentView();
  const [column, setColumn] = useState<SortKey>("name");
  const [ascending, setAscending] = useState(true);
  const sort = section === "size" ? "sizeBytes" : section === "date" ? "installDate" : column;
  const asc = section === "installed" && ascending;
  const [selected, select] = useState<InstalledProgram>();
  const [wizard, setWizard] = useState<"confirm" | "preview">();
  const matches = programs
    .filter(p => section === "installed" || p[sort] !== null)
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
  return (
    <Screen id="programas">
      <div className="actions">
        <label className="search">
          <Search />
          <input
            type="search"
            aria-label={PROGRAMS_MESSAGES.searchLabel}
            placeholder="Pesquisar programas…"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
        </label>
        <button
          title="Atualizar programas"
          className="btn"
          disabled={loading}
          onClick={() => inventory()}
        >
          <RefreshCw />
        </button>
        <button
          className="btn"
          disabled={!active || loading}
          onClick={() => setWizard("preview")}
        >
          Procurar resíduos
        </button>
        <button
          className="btn primary"
          disabled={!active || !command(active) || loading}
          onClick={() => setWizard("confirm")}
        >
          <PackageMinus />
          Desinstalar
        </button>
      </div>
      {active && !command(active) && (
        <p>Este programa não tem desinstalador oficial registado.</p>
      )}
      {loading || error || !matches.length ? (
        <p className="panel">
          {loading
            ? PROGRAMS_MESSAGES.loading
            : error
              ? "Não foi possível ler o registo. Atualiza a lista."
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
                    <td>
                      <button>
                        <span className="initial">{p.name[0]}</span>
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
          </p>
        </>
      )}
      {wizard && selected && (
        <Wizard
          program={selected}
          preview={wizard === "preview"}
          close={() => setWizard(undefined)}
        />
      )}
    </Screen>
  );
}

function Wizard({
  program,
  preview,
  close,
}: {
  program: InstalledProgram;
  preview: boolean;
  close: () => void;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  const [phase, setPhase] = useState<
    "confirm" | "running" | "scanning" | "results" | "error"
  >(preview ? "scanning" : "confirm");
  const [items, setItems] = useState<Residual[]>([]);
  const [error, setError] = useState("");
  const [selected, setSelected] = useState<string[]>([]);
  const busy = phase === "running" || phase === "scanning";
  async function scan() {
    setPhase("scanning");
    try {
      setItems(await detectResiduals(program.name));
      setPhase("results");
    } catch {
      setError("Não foi possível procurar resíduos.");
      setPhase("error");
    }
  }
  useEffect(() => {
    const dialog = ref.current!;
    dialog.showModal();
    if (preview) void scan();
    return () => dialog.close();
  }, []);
  async function uninstall() {
    setPhase("running");
    const { inventory, capacity } = useWorkspace.getState();
    let failure = "";
    try {
      const result = await uninstallProgram(command(program)!);
      if (result.status !== "success")
        failure = result.failure
          ? UNINSTALL_FAILURE_MESSAGES[result.failure](result.exitCode)
          : "O desinstalador não está disponível.";
      await Promise.all([inventory(), capacity()]);
      const current = useWorkspace.getState();
      if (
        !failure &&
        (current.error ||
          current.programs.some((p) => key(p.name) === key(program.name)))
      )
        failure =
          "Não foi possível confirmar a remoção no registo. Verifica o programa antes de continuar.";
    } catch {
      failure = "Não foi possível iniciar ou verificar a desinstalação.";
    }
    useLastOperation
      .getState()
      .record({
        finishedAt: Date.now(),
        source: `Desinstalação de ${program.name}`,
        items: [
          {
            category: "Desinstalador oficial",
            path: program.name,
            status: failure ? "failed" : "deleted",
            freedBytes: 0,
            detail: failure || null,
          },
        ],
      });
    if (failure) {
      setError(failure);
      setPhase("error");
      return;
    }
    await scan();
  }
  function review() {
    const plan = useDeletionPlan.getState();
    plan.setCandidates(
      items
        .filter((x) => selected.includes(x.path))
        .map((x) => ({
          ...x,
          kind: "directory",
          protected: false,
          registry: x.residualType === "registryUninstallKey",
          categoryId: x.residualType,
          categoryLabel: RESIDUAL_TYPE_LABELS[x.residualType],
        })),
    );
    plan.openDialog(`Resíduos de ${program.name}`);
    close();
  }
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
            {isDemo
              ? "Demonstração: a desinstalação será simulada."
              : "O Cleanarator vai executar o desinstalador oficial e procurar resíduos após a remoção."}
          </p>
          <p className="path dim">{command(program)}</p>
          {!program.uninstallString && (
            <p className="fail">
              A desinstalação é silenciosa e não pede nova confirmação.
            </p>
          )}
        </>
      )}
      {busy && (
        <p role="status">
          {phase === "running"
            ? "A aguardar o desinstalador oficial…"
            : "A procurar resíduos…"}
        </p>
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
              ? "Programa instalado. Os itens associados são apenas para consulta."
              : "Desinstalação concluída. Confirma que os resíduos não contêm dados importantes."}
          </p>
          {!items.length && <p>Não foram encontrados resíduos.</p>}
          {items.map((x) => (
            <label className="residue" key={x.path}>
              {!preview && (
                <input
                  type="checkbox"
                  checked={selected.includes(x.path)}
                  onChange={(e) =>
                    setSelected(
                      e.target.checked
                        ? [...selected, x.path]
                        : selected.filter((p) => p !== x.path),
                    )
                  }
                />
              )}
              <span>
                {RESIDUAL_TYPE_LABELS[x.residualType]} ·{" "}
                {formatSize(x.sizeBytes)}
                <small>{x.path}</small>
              </span>
            </label>
          ))}
        </>
      )}
      {!busy && (
        <div className="dialog-buttons">
          <button className="btn" onClick={close}>
            {phase === "confirm" ? "Cancelar" : "Fechar"}
          </button>
          {phase === "confirm" && (
            <button className="btn danger" onClick={uninstall}>
              Confirmar desinstalação
            </button>
          )}
          {phase === "results" && !preview && items.length > 0 && (
            <button
              className="btn primary"
              disabled={!selected.length}
              onClick={review}
            >
              Rever seleção
            </button>
          )}
        </div>
      )}
    </dialog>
  );
}
