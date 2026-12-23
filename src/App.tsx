import type { ComponentType } from "react";
import { Sidebar } from "./components/Sidebar";
import { DeleteDialog } from "./components/DeleteDialog";
import { DashboardScreen } from "./screens/DashboardScreen";
import { ProgramsScreen } from "./screens/ProgramsScreen";
import { SystemCleanupScreen } from "./screens/SystemCleanupScreen";
import { DeveloperScreen } from "./screens/DeveloperScreen";
import { ReportScreen } from "./screens/ReportScreen";
import { useCurrentView } from "./state/useCurrentView";
import type { ViewId } from "./state/navigation";
import "./App.css";

const SCREENS: Record<ViewId, ComponentType> = {
  dashboard: DashboardScreen,
  programas: ProgramsScreen,
  sistema: SystemCleanupScreen,
  developer: DeveloperScreen,
  relatorio: ReportScreen,
};

function App() {
  const { current, setCurrent } = useCurrentView();
  const ActiveScreen = SCREENS[current];
  return (
    <div className="app app-shell">
      <Sidebar current={current} onNavigate={setCurrent} />
      <main className="app-main">
        <header className="topbar">
          <div className="topbar-context"><span>ESPAÇO DE TRABALHO</span><b>/</b>{VIEWS[current].label}</div>
          <div className="topbar-status"><i /> Aplicação local <span>·</span> Windows</div>
        </header>
        <div className="main-content">
        <ActiveScreen />
        </div>
      </main>
      {/* Diálogo de confirmação transversal (P-04): instância única para
          todas as vistas de limpeza. */}
      <DeleteDialog />
    </div>
  );
}

import { VIEWS } from "./state/navigation";

export default App;
