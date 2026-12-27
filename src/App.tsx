import { useEffect, useState } from "react";
import { Moon, Sun, Menu, CircleHelp, X } from "lucide-react";
import { Sidebar } from "./components/Sidebar";
import { DeleteDialog } from "./components/DeleteDialog";
import { DashboardScreen } from "./screens/DashboardScreen";
import { ProgramsScreen } from "./screens/ProgramsScreen";
import { SystemCleanupScreen } from "./screens/SystemCleanupScreen";
import { DeveloperScreen } from "./screens/DeveloperScreen";
import { ReportScreen } from "./screens/ReportScreen";
import { DiskScreen } from "./screens/DiskScreen";
import { Screen } from "./components/Screen";
import { useCurrentView } from "./state/useCurrentView";
import { VIEWS } from "./state/navigation";
import { refresh, useWorkspace } from "./state/workspace";
import { isDemo } from "./api";
import "@fontsource-variable/dm-sans";
import "./App.css";

const screens = {
  dashboard: DashboardScreen,
  programas: ProgramsScreen,
  sistema: SystemCleanupScreen,
  developer: DeveloperScreen,
  relatorio: ReportScreen,
  disco: DiskScreen,
  settings: SettingsScreen,
};
function SettingsScreen() {
  const { light, automatic, toggle } = useWorkspace();
  return (
    <Screen id="settings">
      <div className="panel settings">
        <label>
          Tema claro
          <input
            type="checkbox"
            checked={light}
            onChange={() => toggle("light")}
          />
        </label>
        <label>
          Analisar temporários e caches ao iniciar
          <input
            type="checkbox"
            checked={automatic}
            onChange={() => toggle("automatic")}
          />
        </label>
        <p className="dim">
          As preferências ficam guardadas neste dispositivo. O histórico e os
          caminhos analisados são mantidos apenas durante a sessão.
        </p>
      </div>
    </Screen>
  );
}
export default function App() {
  const { current, setCurrent } = useCurrentView();
  const Active = screens[current];
  const [menu, setMenu] = useState(false);
  const { light, toggle } = useWorkspace();
  useEffect(() => {
    refresh(useWorkspace.getState().automatic);
  }, []);
  return (
    <div
      className={`app ${light ? "light" : ""} ${menu ? "menu" : ""}`}
      onKeyDown={(e) => {
        if (e.key === "Escape") setMenu(false);
      }}
    >
      {menu && <div className="shade" onClick={() => setMenu(false)} />}
      <Sidebar
        current={current}
        close={() => setMenu(false)}
        onNavigate={(id) => {
          setCurrent(id);
          setMenu(false);
        }}
      />
      <main key={current}>
        <div className="wrap">
          <header className="top">
            <button
              className="mobile"
              aria-label="Menu"
              onClick={() => setMenu(true)}
            >
              <Menu />
            </button>
            <h1>{VIEWS[current].label}</h1>
            <div className="tools">
              {isDemo && <span className="demo-tag">Demo</span>}
              <button
                className="icon"
                title={light ? "Tema escuro" : "Tema claro"}
                onClick={() => toggle("light")}
              >
                {light ? <Moon /> : <Sun />}
              </button>
              <button
                className="icon"
                title="Ajuda"
                onClick={() => document.querySelector("dialog")?.showModal()}
              >
                <CircleHelp />
              </button>
            </div>
          </header>
          <Active />
        </div>
      </main>
      <dialog>
        <div className="between">
          <h2>Ajuda</h2>
          <button
            className="icon"
            aria-label="Fechar"
            onClick={() => document.querySelector("dialog")?.close()}
          >
            <X />
          </button>
        </div>
        {isDemo && (
          <p className="ok">
            Modo de demonstração: dados fictícios. Nenhuma ação afeta o teu PC.
            Para usar dados reais, abre a aplicação para Windows.
          </p>
        )}
        <p>
          <b>Desinstalador</b> — seleciona um programa e segue o assistente
          oficial. Confirma que o programa foi removido antes de apagar
          resíduos.
        </p>
        <p>
          <b>Limpeza</b> — fecha as aplicações, revê as categorias e confirma
          apenas os itens de que não precisas. A eliminação é permanente.
        </p>
        <p>
          <b>Análise de disco</b> — escolhe uma unidade ou pasta e abre os
          blocos do mapa para explorar o espaço ocupado. Esta análise é só de
          leitura.
        </p>
        <p>
          <b>Developer</b> — escolhe as pastas dos projetos e revê os artefactos
          encontrados. Exporta os relatórios no Histórico antes de fechar a
          aplicação.
        </p>
      </dialog>
      <DeleteDialog />
    </div>
  );
}
