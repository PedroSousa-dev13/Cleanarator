import { useEffect, useState } from "react";
import { Moon, Sun, Menu, CircleHelp, X } from "lucide-react";
import { ToolFinder } from "./components/ToolFinder";
import { Sidebar } from "./components/Sidebar";
import { DeleteDialog } from "./components/DeleteDialog";
import { DashboardScreen } from "./screens/DashboardScreen";
import { ProgramsScreen } from "./screens/ProgramsScreen";
import { SystemCleanupScreen } from "./screens/SystemCleanupScreen";
import { AppCleanupScreen } from "./screens/AppCleanupScreen";
import { DeveloperScreen } from "./screens/DeveloperScreen";
import { ReportScreen } from "./screens/ReportScreen";
import { DiskScreen } from "./screens/DiskScreen";
import { SettingsScreen } from "./screens/SettingsScreen";
import { useSettings } from "./state/settings";
import { filterLastOperations } from "./state/operationValidation";
import { useCurrentView } from "./state/useCurrentView";
import { VIEWS } from "./state/navigation";
import { refresh, useWorkspace } from "./state/workspace";
import { useLastOperation } from "./state/lastOperation";
import { useDeveloperAnalysis } from "./state/developer";
import { isDemo } from "./api";
import { APP_MESSAGES } from "./i18n/messages";
import "@fontsource-variable/dm-sans";
import "./App.css";

const screens = {
  dashboard: DashboardScreen,
  programas: ProgramsScreen,
  sistema: SystemCleanupScreen,
  apps: AppCleanupScreen,
  developer: DeveloperScreen,
  relatorio: ReportScreen,
  disco: DiskScreen,
  settings: SettingsScreen,
};
export default function App() {
  const { current, setCurrent } = useCurrentView();
  const Active = screens[current];
  const [menu, setMenu] = useState(false);
  const { light, toggle } = useWorkspace();
  useEffect(() => {
    refresh(useWorkspace.getState().automatic);
    // M0.3: carrega definições persistentes e aplica a workspace, histórico
    // e pastas Developer (migração única do localStorage ocorre em settings.ts).
    void useSettings
      .getState()
      .load()
      .then((s) => {
        useWorkspace.setState({ light: s.lightTheme, automatic: s.autoScan });
        useLastOperation
          .getState()
          .applyFromSettings(
            s.rememberHistory,
            filterLastOperations(s.history),
          );
        useDeveloperAnalysis
          .getState()
          .applyPersistedRoots(s.developerRoots);
      });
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
              aria-label={APP_MESSAGES.menuLabel}
              onClick={() => setMenu(true)}
            >
              <Menu />
            </button>
            <h1>{VIEWS[current].label}</h1>
            <div className="tools">
              <ToolFinder />
              {isDemo && (
                <span className="demo-tag">{APP_MESSAGES.demoTag}</span>
              )}
              <button
                className="icon"
                title={
                  light
                    ? APP_MESSAGES.darkTheme
                    : APP_MESSAGES.lightTheme
                }
                onClick={() => toggle("light")}
              >
                {light ? <Moon /> : <Sun />}
              </button>
              <button
                className="icon"
                title={APP_MESSAGES.helpLabel}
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
          <h2>{APP_MESSAGES.helpTitle}</h2>
          <button
            className="icon"
            aria-label={APP_MESSAGES.closeLabel}
            onClick={() =>
              document.querySelector<HTMLDialogElement>("#help")?.close()
            }
          >
            <X />
          </button>
        </div>
        {isDemo && <p className="ok">{APP_MESSAGES.demoHelp}</p>}
        <p>
          {APP_MESSAGES.shortcutHelpBefore}
          <b>Ctrl + K</b>
          {APP_MESSAGES.shortcutHelpAfter}
        </p>
        <p>
          <b>{APP_MESSAGES.helpUninstallTitle}</b>
          {APP_MESSAGES.helpUninstallBody}
        </p>
        <p>
          <b>{APP_MESSAGES.helpCleanupTitle}</b>
          {APP_MESSAGES.helpCleanupBody}
        </p>
        <p>
          <b>{APP_MESSAGES.helpDiskTitle}</b>
          {APP_MESSAGES.helpDiskBody}
        </p>
        <p>
          <b>{APP_MESSAGES.helpDeveloperTitle}</b>
          {APP_MESSAGES.helpDeveloperBody}
        </p>
      </dialog>
      <DeleteDialog />
    </div>
  );
}
