import { useEffect, useState, type FormEvent } from "react";
import { save } from "@tauri-apps/plugin-dialog";
import { isDemo, exportDiagnostics, getRestorePointStatus, getScheduleInfo, runScheduleNow, sameSchedule, saveSchedule } from "../api";
import type { RestorePointStatusReport, ScheduleCategory, ScheduleInfo, ScheduleProfile } from "../api";
import { Screen } from "../components/Screen";
import { useCurrentView } from "../state/useCurrentView";
import { useSettings, DEFAULT_SCHEDULE } from "../state/settings";
import { useWorkspace } from "../state/workspace";
import { useLastOperation } from "../state/lastOperation";
import { useDiskScan } from "../state/disk";
import { useSystemCleanAnalysis } from "../state/cleanup";
import {
  APP_MESSAGES,
  DIAGNOSTICS_MESSAGES,
  DELETE_REASON_MESSAGES,
  DELETE_STATUS_MESSAGES,
  REPORT_MESSAGES,
  SCHEDULE_MESSAGES,
  SETTINGS_MESSAGES,
} from "../i18n/messages";
function formatBytes(bytes: number): string { if (!Number.isFinite(bytes) || bytes <= 0) return '0 B'; const u=['B','KB','MB','GB','TB']; let v=bytes,i=0; while(v>=1024&&i<u.length-1){v/=1024;i++;} return `${v.toFixed(i===0?0:1)} ${u[i]}`; }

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

  const [scheduleInfo, setScheduleInfo] = useState<ScheduleInfo | null>(null);
  const [scheduleDraft, setScheduleDraft] = useState<ScheduleProfile>(DEFAULT_SCHEDULE);
  const [scheduleBusy, setScheduleBusy] = useState<"save" | "run" | null>(null);
  const [scheduleMsg, setScheduleMsg] = useState<{ kind: "ok" | "err"; text: string } | null>(null);

  useEffect(() => {
    if (section !== "schedule") return;
    let cancelled = false;
    void getScheduleInfo().then((info) => {
      if (cancelled) return;
      setScheduleInfo(info);
      setScheduleDraft(info.profile);
    }).catch(() => {
      if (!cancelled) setScheduleMsg({ kind: "err", text: SCHEDULE_MESSAGES.saveError });
    });
    return () => { cancelled = true; };
  }, [section]);

  function updateSchedule<K extends keyof ScheduleProfile>(key: K, value: ScheduleProfile[K]) {
    setScheduleDraft((prev) => ({ ...prev, [key]: value }));
  }

  function toggleScheduleCategory(category: ScheduleCategory) {
    setScheduleDraft((prev) => {
      const has = prev.categories.includes(category);
      const categories = has ? prev.categories.filter((c) => c !== category) : [...prev.categories, category];
      return { ...prev, categories: categories.length > 0 ? categories : prev.categories };
    });
  }

  const unsavedSchedule = !scheduleInfo || !sameSchedule(scheduleDraft, scheduleInfo.profile);
  const invalidBinMode = scheduleDraft.deleteMode === "recycle" &&
    scheduleDraft.categories.includes("recycleBin");

  async function handleSaveSchedule(event: FormEvent) {
    event.preventDefault();
    if (scheduleBusy || (scheduleDraft.enabled && invalidBinMode)) return;
    if (scheduleDraft.enabled && scheduleDraft.deleteMode === "permanent" &&
        !window.confirm(SCHEDULE_MESSAGES.confirmPermanentSchedule)) return;
    setScheduleBusy("save");
    setScheduleMsg(null);
    try {
      const res = await saveSchedule(scheduleDraft);
      if (res.error) {
        setScheduleMsg({ kind: "err", text: SCHEDULE_MESSAGES.errorCodes[res.error] ?? SCHEDULE_MESSAGES.saveError });
        const fresh = await getScheduleInfo().catch(() => null);
        setScheduleInfo(fresh);
        if (fresh) useSettings.setState((s) => ({ settings: { ...s.settings, schedule: fresh.profile } }));
        return;
      }
      setScheduleDraft(res.profile);
      setScheduleInfo((prev) => ({
        profile: res.profile,
        taskName: prev?.taskName ?? "CleanaratorAutoCleanup",
        taskRegistered: res.taskRegistered,
        nextRunAtMs: prev?.nextRunAtMs ?? null,
        lastReport: prev?.lastReport ?? null,
      }));
      useSettings.setState((s) => ({ settings: { ...s.settings, schedule: res.profile } }));
      setScheduleMsg({ kind: "ok", text: res.profile.enabled ? SCHEDULE_MESSAGES.saved : SCHEDULE_MESSAGES.removed });
      const fresh = await getScheduleInfo().catch(() => null);
      if (fresh) { setScheduleInfo(fresh); setScheduleDraft(fresh.profile); useSettings.setState((s) => ({ settings: { ...s.settings, schedule: fresh.profile } })); }
    } catch {
      setScheduleMsg({ kind: "err", text: SCHEDULE_MESSAGES.saveError });
    } finally {
      setScheduleBusy(null);
    }
  }

  async function handleRunScheduleNow() {
    if (scheduleBusy || unsavedSchedule || invalidBinMode) return;
    if (scheduleDraft.deleteMode === "permanent" && !window.confirm(SCHEDULE_MESSAGES.confirmPermanentRun)) return;
    setScheduleBusy("run");
    setScheduleMsg(null);
    try {
      const res = await runScheduleNow(scheduleDraft);
      if (res.status === "completed") {
        setScheduleMsg({ kind: "ok", text: SCHEDULE_MESSAGES.runNowDone });
        const fresh = await getScheduleInfo().catch(() => null);
        if (fresh) { setScheduleInfo(fresh); setScheduleDraft(fresh.profile); }
      } else {
        setScheduleMsg({ kind: "err", text: SCHEDULE_MESSAGES.statusLabels[res.status] ?? SCHEDULE_MESSAGES.runNowError });
      }
    } catch {
      setScheduleMsg({ kind: "err", text: SCHEDULE_MESSAGES.runNowError });
    } finally {
      setScheduleBusy(null);
    }
  }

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
      const analysis = useSystemCleanAnalysis.getState();
      if (analysis.status === "done") void analysis.analyze();
      const disk = useDiskScan.getState();
      if (disk.trail.length) void disk.browse(disk.trail);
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

        {section === "schedule" && (
          <form onSubmit={(e) => void handleSaveSchedule(e)}>
            <h3>{SCHEDULE_MESSAGES.title}</h3>
            <p className="dim">{SCHEDULE_MESSAGES.intro}</p>
            <p className="dim">{SCHEDULE_MESSAGES.neverDeletesWithoutOptIn}</p>

            <label>
              {SCHEDULE_MESSAGES.enabledLabel}
              <input
                type="checkbox"
                checked={scheduleDraft.enabled}
                onChange={(e) => updateSchedule("enabled", e.target.checked)}
              />
            </label>
            <p className="dim">{SCHEDULE_MESSAGES.enabledHint}</p>

            <label>
              {SCHEDULE_MESSAGES.frequencyLabel}
              <select
                value={scheduleDraft.frequency}
                onChange={(e) => updateSchedule("frequency", e.target.value as ScheduleProfile["frequency"])}
              >
                <option value="daily">{SCHEDULE_MESSAGES.frequencyDaily}</option>
                <option value="weekly">{SCHEDULE_MESSAGES.frequencyWeekly}</option>
              </select>
            </label>

            {scheduleDraft.frequency === "weekly" && (
              <label>
                {SCHEDULE_MESSAGES.weekdayLabel}
                <select
                  value={scheduleDraft.weekday ?? "mon"}
                  onChange={(e) => updateSchedule("weekday", e.target.value as ScheduleProfile["weekday"])}
                >
                  {(["mon","tue","wed","thu","fri","sat","sun"] as const).map((day) => (
                    <option key={day} value={day}>{SCHEDULE_MESSAGES.weekdays[day]}</option>
                  ))}
                </select>
              </label>
            )}

            <label>
              {SCHEDULE_MESSAGES.timeLabel}
              <input
                type="time"
                value={scheduleDraft.time}
                onChange={(e) => updateSchedule("time", e.target.value)}
              />
            </label>
            <p className="dim">{SCHEDULE_MESSAGES.timeHint}</p>

            <fieldset className="panel report-categories">
              <legend>{SCHEDULE_MESSAGES.categoriesLabel}</legend>
              <p className="dim">{SCHEDULE_MESSAGES.categoryHint}</p>
              {(["userTemp", "browserCache", "recycleBin"] as ScheduleCategory[]).map((cat) => (
                <label key={cat}>
                  {SCHEDULE_MESSAGES.categoryLabels[cat]}
                  <input
                    type="checkbox"
                    checked={scheduleDraft.categories.includes(cat)}
                    onChange={() => toggleScheduleCategory(cat)}
                  />
                </label>
              ))}
            </fieldset>

            <label>
              {SCHEDULE_MESSAGES.modeLabel}
              <select
                value={scheduleDraft.deleteMode}
                onChange={(e) => updateSchedule("deleteMode", e.target.value as ScheduleProfile["deleteMode"])}
              >
                <option value="recycle">{SCHEDULE_MESSAGES.modeRecycle}</option>
                <option value="permanent">{SCHEDULE_MESSAGES.modePermanent}</option>
              </select>
            </label>
            <p className="dim">{SCHEDULE_MESSAGES.modeHint}</p>
            {invalidBinMode && <p role="alert" className="fail">{SCHEDULE_MESSAGES.binModeError}</p>}
            {scheduleInfo && unsavedSchedule && <p className="dim">{SCHEDULE_MESSAGES.saveBeforeRun}</p>}

            <div className="actions">
              <button type="submit" className="btn primary" disabled={scheduleBusy !== null || (scheduleDraft.enabled && invalidBinMode)}>
                {scheduleBusy === "save" ? SCHEDULE_MESSAGES.saving : SCHEDULE_MESSAGES.saveButton}
              </button>
              <button type="button" className="btn" disabled={scheduleBusy !== null || invalidBinMode || unsavedSchedule} onClick={() => void handleRunScheduleNow()}>
                {scheduleBusy === "run" ? SCHEDULE_MESSAGES.runningNow : SCHEDULE_MESSAGES.runNowButton}
              </button>
            </div>

            {scheduleMsg && (
              <p role={scheduleMsg.kind === "err" ? "alert" : "status"} className={scheduleMsg.kind === "err" ? "fail" : "ok"}>
                {scheduleMsg.text}
              </p>
            )}

            <section className="panel report-categories" aria-live="polite">
              <h3>{SCHEDULE_MESSAGES.statusTitle}</h3>
              <p className="dim">{scheduleInfo?.taskRegistered ? SCHEDULE_MESSAGES.taskRegistered : SCHEDULE_MESSAGES.taskNotRegistered}</p>
              <p className="dim">
                {SCHEDULE_MESSAGES.nextRunLabel}: {scheduleInfo?.nextRunAtMs ? new Date(scheduleInfo.nextRunAtMs).toLocaleString("pt-PT") : SCHEDULE_MESSAGES.nextRunUnknown}
              </p>
            </section>

            <section className="panel report-categories" aria-live="polite">
              <h3>{SCHEDULE_MESSAGES.lastReportTitle}</h3>
              {!scheduleInfo?.lastReport ? (
                <p className="dim">{SCHEDULE_MESSAGES.noLastReport}</p>
              ) : (
                <>
                  <p className="dim">{SCHEDULE_MESSAGES.reportAt(new Date(scheduleInfo.lastReport.finishedAtMs).toLocaleString("pt-PT"))}</p>
                  <p className="dim">{SCHEDULE_MESSAGES.reportPath(scheduleInfo.lastReport.reportPath)}</p>
                  <p className="dim">{SCHEDULE_MESSAGES.reportItems(scheduleInfo.lastReport.itemCount)}</p>
                  <p className="dim">{SCHEDULE_MESSAGES.reportDeleted(scheduleInfo.lastReport.deletedCount)} · {SCHEDULE_MESSAGES.reportRecycled(scheduleInfo.lastReport.recycledCount)} · {SCHEDULE_MESSAGES.reportProtected(scheduleInfo.lastReport.protectedCount)}</p>
                  <p className="dim">{SCHEDULE_MESSAGES.reportFreed(formatBytes(scheduleInfo.lastReport.freedBytes))}</p>
                  <p className="dim">{SCHEDULE_MESSAGES.reportMoved(formatBytes(scheduleInfo.lastReport.movedBytes))}</p>
                  <p className={scheduleInfo.lastReport.failedCount > 0 ? "fail" : "dim"}>{SCHEDULE_MESSAGES.reportFailures(scheduleInfo.lastReport.failedCount)}</p>
                  {scheduleInfo.lastReport.failures.length > 0 && (
                    <details>
                      <summary>{SCHEDULE_MESSAGES.failuresTitle}</summary>
                      <ul className="list">
                        {scheduleInfo.lastReport.failures.map((f) => (
                          <li key={`${f.path}-${f.status}`}>{f.path} — {f.reason ? DELETE_REASON_MESSAGES[f.reason] : DELETE_STATUS_MESSAGES[f.status]}</li>
                        ))}
                      </ul>
                    </details>
                  )}
                </>
              )}
            </section>
          </form>
        )}
      </div>
    </Screen>
  );
}
