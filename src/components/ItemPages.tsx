import { Fragment, useState, type ReactNode } from "react";
import { LIST_MESSAGES } from "../i18n/messages";

const PAGE_SIZE = 200;

// A seleção e o relatório abrangem a lista inteira. Só a página visível
// cria linhas e subscrições no React.
export function ItemPages<T>({
  items, children,
}: {
  items: readonly T[];
  children: (rows: readonly T[]) => ReactNode;
}) {
  const [page, setPage] = useState(0);
  if (items.length <= PAGE_SIZE) return children(items);
  const last = Math.ceil(items.length / PAGE_SIZE) - 1;
  const current = Math.min(page, last);
  const start = current * PAGE_SIZE;
  const rows = items.slice(start, start + PAGE_SIZE);
  return (
    <>
      <div className="actions item-pages">
        <button type="button" className="text" disabled={!current} onClick={() => setPage(current - 1)}>
          {LIST_MESSAGES.previous}
        </button>
        <span role="status">{LIST_MESSAGES.range(start + 1, start + rows.length, items.length)}</span>
        <button type="button" className="text" disabled={current === last} onClick={() => setPage(current + 1)}>
          {LIST_MESSAGES.next}
        </button>
      </div>
      <Fragment key={current}>{children(rows)}</Fragment>
    </>
  );
}
