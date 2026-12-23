import { VIEW_IDS, VIEWS, type ViewId } from "../state/navigation";

type Props = {
  current: ViewId;
  onNavigate: (view: ViewId) => void;
};

export function Sidebar({ current, onNavigate }: Props) {
  return (
    <aside className="app-sidebar">
      <div className="brand"><div className="brand-mark">✳</div><div><h1>Clean<span>arator</span></h1><div className="sub">CUIDADO COM O TEU PC</div></div></div>
      <div className="nav-caption">PRINCIPAL</div>
      <nav aria-label="Navegação principal">
        {VIEW_IDS.map((id) => (
          <button
            key={id}
            className={`nav-link ${id === current ? "active" : ""}`}
            aria-current={id === current ? "page" : undefined}
            onClick={() => onNavigate(id)}
          >
            <span className="nav-icon">{{ dashboard: "◫", programas: "▦", sistema: "✳", developer: "⌘", relatorio: "≡" }[id]}</span>
            <span>{VIEWS[id].label}</span>
            {id === current && <span className="nav-indicator" />}
          </button>
        ))}
      </nav>
      <div className="sidebar-bottom"><span className="sidebar-sparkle">✧</span><strong>Mais espaço.<br/>Mais tranquilidade.</strong><p>Analisa, revê e decide. Sempre ao teu ritmo.</p><span className="preview-label">PRÉ-VISUALIZAÇÃO <b>0.1</b></span></div>
      <div className="sidebar-foot"><i /> Cleanarator <span>v0.1.0</span></div>
    </aside>
  );
}
