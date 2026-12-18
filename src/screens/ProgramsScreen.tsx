import { useEffect, useMemo, useState } from "react";
import {
  listInstalledPrograms,
  type InstalledProgram,
  type InventoryErrorCode,
  type UninstallStatus,
  type ResidualDetection,
  type Residual,
  type ResidualGroup,
  uninstallProgram,
  detectResiduals,
  onDeleteProgress,
  onUninstallProgress,
  onUninstallResiduals,
} from "../api";
import {
  INVENTORY_ERROR_MESSAGES,
  PROGRAMS_MESSAGES,
  UNINSTALL_MESSAGES,
  UNINSTALL_STATUS_MESSAGES,
  RESIDUAL_TYPE_LABELS,
} from "../i18n/messages";
import { Screen } from "../components/Screen";

type ProgramsState =
  | { kind: "loading" }
  | { kind: "ready"; programs: InstalledProgram[] }
  | { kind: "error"; code: InventoryErrorCode };

type ProgramRowState = {
  kind: "idle" | "uninstalling" | "residuals" | "deleting";
  status: string;
};

type ResidualSelection = {
  selected: Set<string>;
  byType: Map<string, Set<string>>;
};

const dateFormatter = new Intl.DateTimeFormat("pt-PT", {
  day: "2-digit",
  month: "2-day",
  year: "numeric",
});

function inventoryErrorCode(error: unknown): InventoryErrorCode {
  return (error as { code?: unknown } | null)?.code === "accessDenied"
    ? "accessDenied"
    : "io";
}

function uninstallStatusToKey(status: UninstallStatus): string {
  return status === "success" ? "success" : status === "failed" ? "failed" : status;
}

/// Pesquisa sem distinguir maiúsculas nem acentos (PT-PT).
function searchKey(value: string): string {
  return value
    .toLowerCase()
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "");
}

function rowKey(program: InstalledProgram): string {
  return [
    program.name,
    program.publisher,
    program.version,
    program.installDate,
    program.uninstallString,
  ].join("\u0000");
}

function formatInstallDate(installDate: string | null): string {
  if (!installDate) return PROGRAMS_MESSAGES.notAvailable;
  const parsed = new Date(`${installDate}T00:00:00`);
  return Number.isNaN(parsed.getTime())
    ? PROGRAMS_MESSAGES.notAvailable
    : dateFormatter.format(parsed);
}

function cellValue(value: string | null): string {
  return value ?? PROGRAMS_MESSAGES.notAvailable;
}

export function ProgramsScreen() {
  const [state, setState] = useState<ProgramsState>({ kind: "loading" });
  const [query, setQuery] = useState("");

  // Estado por programa (para indicar quando um programa está a ser desinstalado)
  const [programStates, setProgramStates] = useState<Record<string, ProgramRowState>>({});

  // Estado dos resíduos detetos
  const [residuals, setResiduals] = useState<ResidualDetection | null>(null);
  const [residualSelection, setResidualSelection] = useState<ResidualSelection>({
    selected: new Set(),
    byType: new Map(),
  });

  // Progresso da desinstalação
  const [uninstallProgress, setUninstallProgress] = useState<{
    active: boolean;
    programName: string | null;
    phase: string;
  }>({ active: false, programName: null, phase: "" });

  useEffect(() => {
    let alive = true;
    listInstalledPrograms()
      .then((programs) => {
        if (alive) setState({ kind: "ready", programs });
      })
      .catch((error: unknown) => {
        if (alive) setState({ kind: "error", code: inventoryErrorCode(error) });
      });
    return () => {
      alive = false;
    };
  }, []);

  // Listener para progresso da desinstalação
  useEffect(() => {
    const unlisten = onUninstallProgress((event) => {
      setUninstallProgress({
        active: true,
        programName: event.currentItem,
        phase: event.phase,
      });
    });

    return () => {
      unlisten.then((fn) => fn());
    };
  }, []);

  // Listener para resíduos detectados
  useEffect(() => {
    const unlisten = onUninstallResiduals((detection) => {
      setResiduals(detection);
      setResidualSelection({
        selected: new Set(),
        byType: new Map(),
      });
    });

    return () => {
      unlisten.then((fn) => fn());
    };
  }, []);

  const programs = state.kind === "ready" ? state.programs : [];
  const visible = useMemo(() => {
    const needle = searchKey(query.trim());
    if (!needle) return programs;
    return programs.filter((program) =>
      [program.name, program.publisher, program.version]
        .filter((value): value is string => value !== null)
        .some((value) => searchKey(value).includes(needle)),
    );
  }, [programs, query]);

  if (state.kind === "loading") {
    return (
      <Screen id="programas">
        <p className="panel loading" role="status" aria-live="polite">
          {PROGRAMS_MESSAGES.loading}
        </p>
      </Screen>
    );
  }

  if (state.kind === "error") {
    return (
      <Screen id="programas">
        <p className="panel error" role="alert" aria-live="assertive">
          {INVENTORY_ERROR_MESSAGES[state.code]}
        </p>
      </Screen>
    );
  }

  // Estado na linha do programa
  function getProgramState(program: InstalledProgram): ProgramRowState {
    return programStates[program.name] || { kind: "idle", status: "" };
  }

  // Toggle seleção de resíduo
  function toggleResidual(residual: Residual) {
    setResidualSelection((prev) => {
      const newSelected = new Set(prev.selected);
      if (newSelected.has(residual.path)) {
        newSelected.delete(residual.path);
      } else {
        newSelected.add(residual.path);
      }

      const newByType = new Map<string, Set<string>>();
      for (const [key, val] of prev.byType) {
        newByType.set(key, new Set(val));
      }
      const typeKey = residual.type;
      if (!newByType.has(typeKey)) {
        newByType.set(typeKey, new Set());
      }
      if (newSelected.has(residual.path)) {
        newByType.get(typeKey)?.add(residual.path);
      } else {
        newByType.get(typeKey)?.delete(residual.path);
      }

      return { selected: newSelected, byType: newByType };
    });
  }

  // Toggle seleção de todos os resíduos de um tipo
  function toggleType(typeKey: string, items: Residual[]) {
    setResidualSelection((prev) => {
      const newSelected = new Set(prev.selected);
      const allSelected = items.every((i) => prev.selected.has(i.path));

      const newByType = new Map<string, Set<string>>();
      for (const [key, val] of prev.byType) {
        newByType.set(key, new Set(val));
      }

      if (allSelected) {
        // Desmarcar todos
        for (const item of items) {
          newSelected.delete(item.path);
          newByType.get(typeKey)?.delete(item.path);
        }
      } else {
        // Marcar todos
        for (const item of items) {
          newSelected.add(item.path);
          newByType.get(typeKey)?.add(item.path);
        }
      }

      return { selected: newSelected, byType: newByType };
    });
  }

  // Executar desinstalação
  async function handleUninstall(program: InstalledProgram) {
    if (!program.uninstallString) {
      alert(UNINSTALL_MESSAGES.noUninstallString);
      return;
    }

    const newState: ProgramRowState = {
      kind: "uninstalling",
      status: UNINSTALL_MESSAGES.programStateUninstalling,
    };
    setProgramStates((prev) => ({
      ...prev,
      [program.name]: newState,
    }));

    try {
      const result = await uninstallProgram(
        program.name,
        program.uninstallString,
        300 // Timeout de 5 minutos
      );

      if (result.status === "success") {
        setUninstallProgress({
          active: false,
          programName: null,
          phase: UNINSTALL_MESSAGES.done,
        });
      } else {
        alert(UNINSTALL_STATUS_MESSAGES[result.status]);
      }
    } catch (e) {
      alert("Erro ao executar desinstalador: " + String(e));
    }

    setProgramStates((prev) => ({
      ...prev,
      [program.name]: { kind: "idle", status: "" },
    }));
  }

  // Procurar resíduos
  async function handleFindResiduals(program: InstalledProgram) {
    setProgramStates((prev) => ({
      ...prev,
      [program.name]: { kind: "residuals", status: UNINSTALL_MESSAGES.detectingResiduals },
    }));

    try {
      const detection = await detectResiduals(program.name, program.version);
      setResiduals(detection);
      setResidualSelection({
        selected: new Set(),
        byType: new Map(),
      });
    } catch (e) {
      alert("Erro a detetar resíduos: " + String(e));
    }

    setProgramStates((prev) => ({
      ...prev,
      [program.name]: { kind: "idle", status: "" },
    }));
  }

  if (state.kind === "loading") {
    return (
      <Screen id="programas">
        <p className="panel loading" role="status" aria-live="polite">
          {PROGRAMS_MESSAGES.loading}
        </p>
      </Screen>
    );
  }

  if (state.kind === "error") {
    return (
      <Screen id="programas">
        <p className="panel error" role="alert" aria-live="assertive">
          {INVENTORY_ERROR_MESSAGES[state.code]}
        </p>
      </Screen>
    );
  }

  return (
    <Screen id="programas">
      {/* Progresso da desinstalação */}
      {uninstallProgress.active && (
        <div className="panel progress" role="status" aria-live="polite">
          <p>{UNINSTALL_MESSAGES.uninstallProgress?.phase || UNINSTALL_MESSAGES uninstalling}...</p>
        </div>
      )}

      {/* Ecrã de resíduos */}
      {residuals && (
        <div className="panel residuals" role="dialog" aria-modal="true" aria-labelledby="residuals-title">
          <h3 id="residuals-title">{UNINSTALL_MESSAGES.residualsFound}</h3>
          <p>{residuals.residuals.length} resíduos detetados</p>

          {/* Resíduos agrupados por tipo */}
          {residuals.grouped.map((group) => (
            <div key={group.type} className="residual-group">
              <label className="group-header">
                <input
                  type="checkbox"
                  checked={group.items.length > 0 && group.items.every((i) => residualSelection.selected.has(i.path))}
                  onChange={() => toggleType(group.type, group.items)}
                />
                <strong>{RESIDUAL_TYPE_LABELS[group.items[0]?.type as any] || group.type}</strong>
                <span className="count">{group.items.length}</span>
              </label>

              <ul className="residual-list">
                {group.items.map((residual) => (
                  <li key={residual.path} className="residual-item">
                    <label>
                      <input
                        type="checkbox"
                        checked={residualSelection.selected.has(residual.path)}
                        onChange={() => toggleResidual(residual)}
                      />
                      <code>{residual.path}</code>
                    </label>
                  </li>
                ))}
              </ul>
            </div>
          ))}

          {residuals.residuals.length === 0 && (
            <p>{UNINSTALL_MESSAGES.noResiduals}</p>
          )}

          <div className="residual-actions">
            <button
              className="secondary"
              onClick={() => setResiduals(null)}
            >
              {UNINSTALL_MESSAGES.cancel}
            </button>
            <button
              className="primary danger"
              disabled={residualSelection.selected.size === 0}
              onClick={() => alert(`Apagar ${residualSelection.selected.size} itens selecionados`)}
            >
              {UNINSTALL_MESSAGES.delete}
            </button>
          </div>
        </div>
      )}

      {/* Toolbar */}
      <div className="toolbar">
        <label className="field">
          <span>{PROGRAMS_MESSAGES.searchLabel}</span>
          <input
            type="search"
            value={query}
            placeholder={PROGRAMS_MESSAGES.searchPlaceholder}
            onChange={(event) => setQuery(event.target.value)}
          />
        </label>
        <p className="count" role="status">
          {query.trim()
            ? PROGRAMS_MESSAGES.filteredSummary(visible.length, programs.length)
            : PROGRAMS_MESSAGES.summary(programs.length)}
        </p>
      </div>

      {/* Tabela de programas */}
      {programs.length === 0 ? (
        <p className="panel empty">{PROGRAMS_MESSAGES.empty}</p>
      ) : visible.length === 0 ? (
        <p className="panel empty">{PROGRAMS_MESSAGES.noMatches}</p>
      ) : (
        <div className="panel table-wrap">
          <table className="programs">
            <caption className="sr-only">
              {PROGRAMS_MESSAGES.tableCaption}
            </caption>
            <thead>
              <tr>
                <th scope="col">{PROGRAMS_MESSAGES.columns.name}</th>
                <th scope="col">{PROGRAMS_MESSAGES.columns.publisher}</th>
                <th scope="col">{PROGRAMS_MESSAGES.columns.version}</th>
                <th scope="col">
                  {PROGRAMS_MESSAGES.columns.installDate}
                </th>
                <th scope="col">{UNINSTALL_MESSAGES.uninstallButton}</th>
                <th scope="col">{UNINSTALL_MESSAGES.findResidualsButton}</th>
              </tr>
            </thead>
            <tbody>
              {visible.map((program) => {
                const rowState = getProgramState(program);
                const hasUninstallString = !!program.uninstallString;

                return (
                  <tr key={rowKey(program)}>
                    <td>{program.name}</td>
                    <td className="dim">{cellValue(program.publisher)}</td>
                    <td className="dim">{cellValue(program.version)}</td>
                    <td className="dim">{formatInstallDate(program.installDate)}</td>
                    <td>
                      <button
                        disabled={!hasUninstallString || rowState.kind === "uninstalling"}
                        onClick={() => handleUninstall(program)}
                      >
                        {uninstallProgress.active && uninstallProgress.programName === program.name
                          ? UNINSTALL_MESSAGES.uninstallProgress
                          : UNINSTALL_MESSAGES.uninstallButton}
                      </button>
                    </td>
                    <td>
                      <button
                        disabled={rowState.kind !== "idle"}
                        onClick={() => handleFindResiduals(program)}
                      >
                        {UNINSTALL_MESSAGES.findResidualsButton}
                      </button>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      )}
    </Screen>
  );
}