import type { ReactNode } from "react";
import { VIEWS, type ViewId } from "../state/navigation";
import { useCurrentView } from "../state/useCurrentView";

export function Screen({ id, children }: { id: ViewId; children: ReactNode }) {
  const { section, setCurrent } = useCurrentView();
  const view = VIEWS[id];
  return (
    <section className="screen">
      <nav className="subnav" aria-label={view.label}>
        {view.sections.map(({ id: key, icon: Icon, label }) => (
          <button
            key={key}
            aria-current={section === key ? "page" : undefined}
            onClick={() => setCurrent(id, key)}
          >
            <Icon />
            {label}
          </button>
        ))}
      </nav>
      <p className="lede">
        {view.sections.find((item) => item.id === section)?.hint}
      </p>
      {children}
    </section>
  );
}
