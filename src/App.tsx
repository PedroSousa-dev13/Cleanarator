import { useEffect, useState } from "react";
import { Moon, Sun, Menu, CircleHelp, X } from "lucide-react";
import { ToolFinder } from "./components/ToolFinder";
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
import { useLastOperation } from "./state/lastOperation";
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
  const general = useCurrentView((s) => s.section === "general");
  const { remember, changeRetention, storageError } = useLastOperation();
  const { light, automatic, toggle } = useWorkspace();
  return (
    <Screen id="settings">
      <div className="panel settings">
        {general ? (
          <>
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
          </>
        ) : (
          <>
            {!isDemo && (
              <label>
                Guardar o histórico neste dispositivo
                <input
                  type="checkbox"
                  checked={remember}
                  onChange={() => {
                    if (
                      !remember ||
                      window.confirm(
                        "Apagar o histórico guardado? Os resultados atuais continuam disponíveis até fechares a aplicação.",
                      )
                    ) {
                      changeRetention(!remember);
                    }
                  }}
                />
              </label>
            )}
            <p className="dim">
              {isDemo
                ? "O histórico da demonstração é fictício e não fica guardado."
                : "Por predefinição, o histórico só dura uma sessão. Se ativares esta opção, os últimos 20 relatórios, incluindo caminhos, podem ficar guardados localmente. Desativa-a para apagar os relatórios guardados."}
            </p>
            {storageError && (
              <p role="alert" className="fail">
                {storageError}
              </p>
            )}
            {!isDemo && (
              <p className="dim">
                As cópias das chaves de registo são independentes do histórico.
                Encontram-se em %LOCALAPPDATA%\Cleanarator\Registo.
              </p>
            )}
          </>
        )}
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
              <ToolFinder />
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
                onClick={() =>
                  document
                    .querySelector<HTMLDialogElement>("#help")
                    ?.showModal()
                }
              >
                <CircleHelp />
              </button>
            </div>
          </header>
          <Active />
        </div>
      </main>
      <dialog id="help">
        <div className="between">
          <h2>Ajuda</h2>
          <button
            className="icon"
            aria-label="Fechar"
            onClick={() =>
              document.querySelector<HTMLDialogElement>("#help")?.close()
            }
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
          Usa <b>Ctrl + K</b> para pesquisar todos os menus e funções. As opções
          sob o título mudam a vista da ferramenta.
        </p>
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
          <b>Developer</b> — compara caches globais, projetos e imagens Docker.
          Exporta os relatórios no Histórico antes de fechar a aplicação.
        </p>
      </dialog>
      <DeleteDialog />
    </div>
  );
}
