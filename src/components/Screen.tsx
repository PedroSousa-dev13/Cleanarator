import type { ReactNode } from "react";
import { VIEWS, type ViewId } from "../state/navigation";
export function Screen({ id, children }: { id: ViewId; children: ReactNode }) {
  return (
    <section className="screen">
      <p className="lede">{VIEWS[id].lede}</p>
      {children}
    </section>
  );
}
