import { useEffect, useMemo, useState } from "react";
import {
  listInstalledPrograms,
  type InstalledProgram,
  type InventoryErrorCode,
} from "../api";
import { INVENTORY_ERROR_MESSAGES, PROGRAMS_MESSAGES } from "../i18n/messages";
import { Screen } from "../components/Screen";

type ProgramsState =
  | { kind: "loading" }
  | { kind: "ready"; programs: InstalledProgram[] }
  | { kind: "error"; code: InventoryErrorCode };

const dateFormatter = new Intl.DateTimeFormat("pt-PT", {
  day: "2-digit",
  month: "2-digit",
  year: "numeric",
});

function inventoryErrorCode(error: unknown): InventoryErrorCode {
  return (error as { code?: unknown } | null)?.code === "accessDenied"
    ? "accessDenied"
    : "io";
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

  return (
    <Screen id="programas">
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
              </tr>
            </thead>
            <tbody>
              {visible.map((program) => (
                <tr key={rowKey(program)}>
                  <td>{program.name}</td>
                  <td className="dim">{cellValue(program.publisher)}</td>
                  <td className="dim">{cellValue(program.version)}</td>
                  <td className="dim">{formatInstallDate(program.installDate)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </Screen>
  );
}