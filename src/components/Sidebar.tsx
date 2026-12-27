import {
  LayoutDashboard,
  PackageMinus,
  BrushCleaning,
  ChartPie,
  SquareTerminal,
  History,
  Settings,
  Monitor,
  X,
} from "lucide-react";
import { VIEWS, type ViewId } from "../state/navigation";
import { isDemo } from "../api";
const icons = {
  dashboard: LayoutDashboard,
  programas: PackageMinus,
  sistema: BrushCleaning,
  disco: ChartPie,
  developer: SquareTerminal,
  relatorio: History,
  settings: Settings,
};
export function Sidebar({
  current,
  onNavigate,
  close,
}: {
  current: ViewId;
  onNavigate: (view: ViewId) => void;
  close: () => void;
}) {
  function link(id: ViewId) {
    const Icon = icons[id];
    return (
      <button
        key={id}
        className="nav-link"
        aria-current={current === id ? "page" : undefined}
        onClick={() => onNavigate(id)}
      >
        <Icon />
        {VIEWS[id].label}
      </button>
    );
  }
  return (
    <aside>
      <div className="brand">
        <img src="/mark.svg" alt="" />
        Cleanarator
        <button className="mobile" onClick={close} aria-label="Fechar menu">
          <X />
        </button>
      </div>
      <nav aria-label="Navegação principal">
        {link("dashboard")}
        <div className="caption">Ferramentas</div>
        {link("programas")}
        {link("sistema")}
        {link("disco")}
        {link("developer")}
        <div className="caption">Gestão</div>
        {link("relatorio")}
        {link("settings")}
      </nav>
      <div className="device">
        <Monitor />
        <div>
          <strong>{isDemo ? "Windows 11" : "Windows"}</strong>
          <small>
            <i />
            {isDemo ? "Modo de demonstração" : "Aplicação local"}
          </small>
        </div>
      </div>
    </aside>
  );
}
