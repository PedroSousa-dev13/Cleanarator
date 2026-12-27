import { create } from "zustand";
import { useSettings } from "./settings";
import {
  analyzeDeveloperCaches,
  analyzeGlobalCaches,
  analyzeDocker,
  type DeveloperScanReport,
} from "../api";

export type DevMode = "tools" | "projects" | "docker";
type Analysis = {
  status: "idle" | "analyzing" | "done" | "error";
  report: DeveloperScanReport | null;
};
interface DeveloperAnalysisState {
  roots: string[];
  scans: Record<DevMode, Analysis>;
  addRoots: (paths: string[]) => void;
  removeRoot: (path: string) => void;
  analyze: (mode: DevMode) => Promise<void>;
  applyPersistedRoots: (roots: string[]) => void;
}
const idle: Analysis = { status: "idle", report: null };
const normalized = (path: string) =>
  path.toLowerCase().replace(/[/]/g, "\\").replace(/\\+$/, "") + "\\";

export const useDeveloperAnalysis = create<DeveloperAnalysisState>()((
  set,
  get,
) => {
  function update(mode: DevMode, analysis: Analysis) {
    set((s) => ({ scans: { ...s.scans, [mode]: analysis } }));
  }
  function changeRoots(roots: string[]) {
    if (get().scans.projects.status === "analyzing") return;
    set((s) => ({ roots, scans: { ...s.scans, projects: idle } }));
    // M0.3: pastas Developer memorizadas em settings.json.
    void useSettings.getState().save({ developerRoots: roots });
  }
  return {
    roots: [],
    scans: { tools: idle, projects: idle, docker: idle },
    addRoots(paths) {
      let roots = get().roots;
      for (const path of paths) {
        if (
          !path.trim() ||
          roots.some((root) => normalized(path).startsWith(normalized(root)))
        )
          continue;
        roots = roots.filter(
          (root) => !normalized(root).startsWith(normalized(path)),
        );
        roots.push(path);
      }
      if (roots !== get().roots) changeRoots(roots);
    },
    removeRoot: (path) =>
      changeRoots(get().roots.filter((root) => root !== path)),
    applyPersistedRoots: (roots) =>
      set((s) => ({ roots: [...roots], scans: { ...s.scans, projects: idle } })),
    async analyze(mode) {
      const { roots, scans } = get();
      if (
        scans[mode].status === "analyzing" ||
        (mode === "projects" && !roots.length)
      )
        return;
      update(mode, { status: "analyzing", report: null });
      try {
        const report = await (mode === "tools"
          ? analyzeGlobalCaches()
          : mode === "docker"
            ? analyzeDocker()
            : analyzeDeveloperCaches(roots));
        update(mode, { status: "done", report });
      } catch {
        update(mode, { status: "error", report: null });
      }
    },
  };
});
