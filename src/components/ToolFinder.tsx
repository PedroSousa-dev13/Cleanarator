import { useEffect, useRef, useState } from "react";
import { ArrowRight, Search, X } from "lucide-react";
import { GROUPS, VIEWS, type SectionId } from "../state/navigation";
import { useCurrentView } from "../state/useCurrentView";

const normalize = (value: string) =>
  value.toLowerCase().normalize("NFD").replace(/\p{M}/gu, "");
const aliases: Partial<Record<SectionId, string>> = {
  installed:
    "atualizar programas aplicações remover desinstalar resíduos registo",
  projects: "build builds rust cargo node.js next.js python",
  tools: "registry cache pacotes dependências",
  map: "escolher pasta disco uso espaço cancelar análise",
  report: "exportar relatório csv recuperar registo",
};
const destinations = GROUPS.flatMap((group) =>
  group.views.flatMap((view) =>
    VIEWS[view].sections.map((section) => ({
      view,
      ...section,
      text: normalize(
        `${group.label} ${VIEWS[view].label} ${section.label} ${section.hint} ${aliases[section.id] ?? ""}`,
      ),
    })),
  ),
);

export function ToolFinder() {
  const ref = useRef<HTMLDialogElement>(null);
  const [query, setQuery] = useState("");
  const { setCurrent } = useCurrentView();
  const words = normalize(query.trim()).split(/\s+/);
  const results = destinations.filter((d) =>
    words.every((word) => d.text.includes(word)),
  );
  function open() {
    if (
      document.querySelector('dialog[open], [role="alertdialog"], .menu aside')
    )
      return;
    ref.current?.showModal();
    ref.current?.querySelector("input")?.focus();
  }
  useEffect(() => {
    function shortcut(e: KeyboardEvent) {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        open();
      }
    }
    window.addEventListener("keydown", shortcut);
    return () => window.removeEventListener("keydown", shortcut);
  }, []);
  function go(target: (typeof destinations)[number]) {
    ref.current?.close();
    setCurrent(target.view, target.id);
    document.querySelector("main")?.scrollTo(0, 0);
  }
  return (
    <>
      <button
        className="finder-btn"
        onClick={open}
        aria-label="Pesquisar ferramentas"
        aria-keyshortcuts="Control+k"
      >
        <Search />
        <span>Pesquisar ferramentas</span>
        <kbd>Ctrl K</kbd>
      </button>
      <dialog
        ref={ref}
        className="finder"
        aria-label="Mapa de ferramentas"
        onClose={() => setQuery("")}
      >
        <div className="between">
          <Search />
          <input
            type="search"
            value={query}
            aria-label="Pesquisar menus e funções"
            placeholder="Pesquisar menus e funções…"
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && results.length) go(results[0]);
            }}
          />
          <button
            className="icon"
            aria-label="Fechar"
            onClick={() => ref.current?.close()}
          >
            <X />
          </button>
        </div>
        <div className="matches" key={query}>
          {!results.length && (
            <p className="dim">
              Sem resultados. Experimenta «Cargo» ou «temporários».
            </p>
          )}
          {results.map((item, index) => (
            <div key={item.id}>
              {item.view !== results[index - 1]?.view && (
                <h3>{VIEWS[item.view].label}</h3>
              )}
              <button onClick={() => go(item)}>
                <item.icon />
                <span>
                  {item.label}
                  <small>{item.hint}</small>
                </span>
                <ArrowRight />
              </button>
            </div>
          ))}
        </div>
      </dialog>
    </>
  );
}
