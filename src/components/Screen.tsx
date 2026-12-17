import type { ReactNode } from "react";
import { VIEWS, type ViewId } from "../state/navigation";

type Props = {
  id: ViewId;
  children?: ReactNode;
};

export function Screen({ id, children }: Props) {
  const view = VIEWS[id];
  return (
    <section className="screen">
      <h2>{view.label}</h2>
      <p className="lede">{view.lede}</p>
      {children ?? <div className="panel empty">{view.empty}</div>}
    </section>
  );
}