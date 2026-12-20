import { VIEW_IDS, VIEWS, type ViewId } from "../state/navigation";

type Props = {
  current: ViewId;
  onNavigate: (view: ViewId) => void;
};

export function Sidebar({ current, onNavigate }: Props) {
  return (
    <aside>
      <h1>
        Clean<span>arator</span>
      </h1>
      <div className="sub">limpeza profunda · desktop</div>
      <nav>
        {VIEW_IDS.map((id) => (
          <button
            key={id}
            className={id === current ? "active" : ""}
            aria-current={id === current ? "page" : undefined}
            onClick={() => onNavigate(id)}
          >
            {VIEWS[id].label}
          </button>
        ))}
      </nav>
    </aside>
  );
}