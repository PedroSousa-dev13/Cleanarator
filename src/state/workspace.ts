import { create } from "zustand";
import {
  diskCapacity,
  listInstalledPrograms,
  type Capacity,
  type InstalledProgram,
} from "../api";
import { useSystemCleanAnalysis } from "./cleanup";
import { useSettings } from "./settings";
interface Workspace {
  disk: Capacity | null;
  programs: InstalledProgram[];
  loading: boolean;
  error: boolean;
  light: boolean;
  automatic: boolean;
  toggle: (key: "light" | "automatic") => void;
  inventory: () => Promise<void>;
  capacity: () => Promise<void>;
}
export const useWorkspace = create<Workspace>((set, get) => ({
  disk: null,
  programs: [],
  loading: false,
  error: false,
  light: false,
  automatic: true,
  toggle(key) {
    const value = !get()[key];
    set({ [key]: value });
    // Persistência em %APPDATA%\Cleanarator\settings.json (M0.3), não localStorage.
    void useSettings
      .getState()
      .save(key === "light" ? { lightTheme: value } : { autoScan: value });
  },
  async inventory() {
    if (get().loading) return;
    set({ loading: true, error: false });
    try {
      set({ programs: await listInstalledPrograms() });
    } catch {
      set({ error: true, programs: [] });
    } finally {
      set({ loading: false });
    }
  },
  async capacity() {
    try {
      set({ disk: await diskCapacity() });
    } catch {
      set({ disk: null });
    }
  },
}));
export function refresh(scan = true) {
  const w = useWorkspace.getState();
  void w.inventory();
  void w.capacity();
  if (scan) void useSystemCleanAnalysis.getState().analyze();
}
