import { useEffect, useState, type FormEvent } from "react";
import { save } from "@tauri-apps/plugin-dialog";
import { isDemo, exportDiagnostics, getRestorePointStatus } from "../api";
import type { RestorePointStatusReport } from "../api";
import { Screen } from "../components/Screen";
import { useCurrentView } from "../state/useCurrentView";
import { useSettings } from "../state/settings";
import { useWorkspace } from "../state/workspace";
import { useLastOperation } from "../state/lastOperation";
import { useSystemCleanAnalysis } from "../state/cleanup";
import {
  APP_MESSAGES,
  DIAGNOSTICS_MESSAGES,
  REPORT_MESSAGES,
  SETTINGS_MESSAGES,
} from "../i18n/messages";

const HIVE_ALIASES: Record<string, string> = {
  hkey_current_user: "hkcu",
  hkcu: "hkcu",
  hkey_local_machine: "hklm",
  hklm: "hklm",
};

function normalizeExclusionInput(raw: string): string {
  const clean = raw
    .trim()
    .replace(/^"|"$/g, "")
    .trim()
    .replace(/\//g, "\\");
  const isUnc = clean.startsWith("\\\\");
  const body = (isUnc ? clean.slice(2) : clean)
    .replace(/\\+/g, "\\")
    .replace(/\\+$/, "");
  return isUnc ? `\\\\${body}` : body;
}

/** Validação de UX — o Rust volta a validar e sanitizar em `save_settings`. */
export function isValidExclusionInput(value: string): boolean {
  const clean = normalizeExclusionInput(value);
  if (!clean || clean.includes("\0")) return false;
  const firstSep = clean.indexOf("\\");
  const firstToken = (firstSep === -1 ? clean : clean.slice(0, firstSep)).toLowerCase();
  if (firstToken in HIVE_ALIASES) {
    const tail = firstSep === -1 ? "" : clean.slice(firstSep + 1).trim();
    return tail.length > 0;
  }
  if (/^[a-zA-Z]:\\.+/.test(clean)) return true;
  if (/^\\\\[^\\]+\\[^\\]+/.test(clean)) return true;
  return false;
}

export function SettingsScreen() {
  const section = useCurrentView((s) => s.section);
  const { settings, warning, saveError, saving, save: saveSettingsStore, dismissWarning } =
    useSettings();
  const { remember, changeRetention, storageError } = useLastOperation();
  const { light, automatic, toggle } = useWorkspace();

  const [input, setInput] = useState("");
  const [formError, setFormError] = useState<string | null>(null);
  const [exportState, setExportState] = useState<
    { kind: "idle" } | { kind: "saving" } | { kind: "done"; text: string } | { kind: "error" }
  >({ kind: "idle" });
  const [restoreStatus, setRestoreStatus] = useState<RestorePointStatusReport | null>(null);
  useEffect(() => {
    void getRestorePointStatus().then(setRestoreStatus).catch(() => setRestoreStatus(null));
  }, []);

  function handleRetentionChange(checked: boolean) {
    if (
      !checked ||
      window.confirm(APP_MESSAGES.settingsConfirmClearHistory)
    ) {
      changeRetention(checked);
    }
  }

  async function persistExclusions(nextList: string[]): Promise<boolean> {
    const ok = await saveSettingsStore({ exclusions: nextList });
    if (ok) {
      // Atualiza imediatamente a análise cache para refletir itens excluídos.
      void useSystemCleanAnalysis.getState().analyze();
    }
    return ok;
  }

  async function handleAddExclusion(event: FormEvent) {
    event.preventDefault();
    setFormError(null);
    const clean = normalizeExclusionInput(input);
    if (!isValidExclusionInput(clean)) {
      setFormError(SETTINGS_MESSAGES.exclusionsInvalid);
      return;
    }
    const duplicate = settings.exclusions.some(
      (item) => normalizeExclusionInput(item).toLowerCase() === clean.toLowerCase(),
    );
    if (duplicate) {
      setFormError(SETTINGS_MESSAGES.exclusionsDuplicate);
      return;
    }
    const ok = await persistExclusions([...settings.exclusions, clean]);
    if (ok) setInput("");
  }

  async function handleRemoveExclusion(item: string) {
    setFormError(null);
    await persistExclusions(settings.exclusions.filter((x) => x !== item));
  }

  async function handleExportDiagnostics() {
    setExportState({ kind: "saving" });
    try {
      if (isDemo) {
        const info = await exportDiagnostics(DIAGNOSTICS_MESSAGES.defaultFilename);
        void info;
        setExportState({
          kind: "done",
          text: DIAGNOSTICS_MESSAGES.demoExported,
        });
        return;
      }
      const chosen = await save({
        title: DIAGNOSTICS_MESSAGES.dialogTitle,
        defaultPath: DIAGNOSTICS_MESSAGES.defaultFilename,
        filters: [{ name: "ZIP", extensions: ["zip"] }],
      });
      if (!chosen) {
        setExportState({ kind: "idle" });
        return;
      }
      const info = await exportDiagnostics(chosen);
      setExportState({
        kind: "done",
        text: DIAGNOSTICS_MESSAGES.exported(info.path),
      });
    } catch {
      setExportState({ kind: "error" });
    }
  }

  return (
    <Screen id="settings">
      <div className="panel settings">
        {(warning || saveError) && (
          <div className="fail" role="alert">
            {warning && (
              <p>
                {warning === "corruptedReset"
                  ? SETTINGS_MESSAGES.warningCorrupted
                  : SETTINGS_MESSAGES.warningUnknownSchema}{" "}
                <button type="button" className="btn" onClick={dismissWarning}>
                  {SETTINGS_MESSAGES.dismissWarning}
                </button>
              </p>
            )}
            {saveError && <p>{SETTINGS_MESSAGES.saveError}</p>}
          </div>
        )}

        {section === "general" && (
          <>
            <label>
              {APP_MESSAGES.settingsLightTheme}
              <input
                type="checkbox"
                checked={light}
                onChange={() => toggle("light")}
              />
            </label>
            <label>
              {APP_MESSAGES.settingsAutomaticScan}
              <input
                type="checkbox"
                checked={automatic}
                onChange={() => toggle("automatic")}
              />
            </label>

            <section className="panel report-categories" aria-live="polite">
              <h3>{SETTINGS_MESSAGES.restorePointSectionTitle}</h3>
              <p className="dim">{SETTINGS_MESSAGES.restorePointSectionHelp}</p>
              <label>
                {SETTINGS_MESSAGES.restorePointToggle}
                <input
                  type="checkbox"
                  checked={settings.restorePoints}
                  onChange={(e) => void saveSettingsStore({ restorePoints: e.target.checked })}
                />
              </label>
              <p className="dim">
                {SETTINGS_MESSAGES.restorePointProtection}: {restoreStatus?.protection === "enabled"
                  ? SETTINGS_MESSAGES.restorePointProtectionEnabled
                  : restoreStatus?.protection === "disabled"
                    ? SETTINGS_MESSAGES.restorePointProtectionDisabled
                    : SETTINGS_MESSAGES.restorePointProtectionUnknown}
              </p>
              {restoreStatus?.protection === "disabled" && (
                <p className="fail" role="status">{SETTINGS_MESSAGES.restorePointProtectionDisabledHelp}</p>
              )}
              <p className="dim">{SETTINGS_MESSAGES.restorePointAdminNote}</p>
              <p className="dim">
                {SETTINGS_MESSAGES.restorePointThresholds(settings.restoreMinItems, Math.round((settings.restoreMinBytes / (1024 ** 3)) * 10) / 10)}
              </p>
            </section>
            <p className="dim">{SETTINGS_MESSAGES.settingsFileNote}</p>
          </>
        )}

        {section === "privacy" && (
          <>
            {!isDemo && (
              <label>
                {APP_MESSAGES.settingsRememberHistory}
                <input
                  type="checkbox"
                  checked={remember}
                  onChange={(e) => handleRetentionChange(e.target.checked)}
                />
              </label>
            )}
            <p className="dim">
              {isDemo
                ? APP_MESSAGES.settingsDemoHistoryNote
                : APP_MESSAGES.settingsHistoryPrivacyNote}
            </p>
            {storageError && (
              <p role="alert" className="fail">
                {REPORT_MESSAGES.storageError}
              </p>
            )}
            {!isDemo && (
              <p className="dim">{APP_MESSAGES.settingsRegistryNote}</p>
            )}

            <section className="panel report-categories" aria-live="polite">
              <h3>{DIAGNOSTICS_MESSAGES.title}</h3>
              <p className="dim">{DIAGNOSTICS_MESSAGES.description}</p>
              <p className="dim">{DIAGNOSTICS_MESSAGES.logsNote}</p>
              <div className="actions">
                <button
                  type="button"
                  className="btn"
                  disabled={exportState.kind === "saving"}
                  onClick={() => void handleExportDiagnostics()}
                >
                  {DIAGNOSTICS_MESSAGES.exportButton}
                </button>
              </div>
              {exportState.kind === "saving" && (
                <p role="status" aria-live="polite" className="dim">
                  {DIAGNOSTICS_MESSAGES.exporting}
                </p>
              )}
              {exportState.kind === "done" && (
                <p role="status" aria-live="polite" className="ok">
                  {exportState.text}
                </p>
              )}
              {exportState.kind === "error" && (
                <p role="alert" className="fail">
                  {DIAGNOSTICS_MESSAGES.exportError}
                </p>
              )}
            </section>
          </>
        )}

        {section === "exclusions" && (
          <>
            <h3>{SETTINGS_MESSAGES.exclusionsTitle}</h3>
            <p className="dim">{SETTINGS_MESSAGES.exclusionsIntro}</p>

            <form onSubmit={(e) => void handleAddExclusion(e)}>
              <div className="exclusion-field">
                <label htmlFor="exclusion-input">
                  {SETTINGS_MESSAGES.exclusionsAddLabel}
                </label>
                <input
                  id="exclusion-input"
                  className="exclusion-input"
                  type="text"
                  value={input}
                  placeholder={SETTINGS_MESSAGES.exclusionsPlaceholder}
                  disabled={saving}
                  onChange={(e) => {
                    setInput(e.target.value);
                    if (formError) setFormError(null);
                  }}
                />
              </div>
              <div className="actions">
                <button
                  type="submit"
                  className="btn primary"
                  disabled={saving || !input.trim()}
                >
                  {SETTINGS_MESSAGES.exclusionsAddButton}
                </button>
              </div>
            </form>

            {formError && (
              <p className="fail" role="alert">
                {formError}
              </p>
            )}

            {settings.exclusions.length === 0 ? (
              <p className="dim">{SETTINGS_MESSAGES.exclusionsEmpty}</p>
            ) : (
              <ul className="exclusions-list">
                {settings.exclusions.map((item) => (
                  <li key={item} className="panel between">
                    <span className="path">{item}</span>
                    <button
                      type="button"
                      className="btn"
                      disabled={saving}
                      aria-label={SETTINGS_MESSAGES.exclusionsRemoveLabel(item)}
                      onClick={() => void handleRemoveExclusion(item)}
                    >
                      {SETTINGS_MESSAGES.exclusionsRemoveButton}
                    </button>
                  </li>
                ))}
              </ul>
            )}

            <p className="dim">{SETTINGS_MESSAGES.exclusionsEffectNote}</p>
          </>
        )}
      </div>
    </Screen>
  );
}
