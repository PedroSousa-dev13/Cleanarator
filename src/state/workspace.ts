import { create } from "zustand";
import {
  diskCapacity,
  listInstalledPrograms,
  type Capacity,
  type InstalledProgram,
} from "../api";
import { useSystemCleanAnalysis } from "./cleanup";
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
  light: localStorage.getItem("light") === "true",
  automatic: localStorage.getItem("automatic") !== "false",
  toggle(key) {
    const value = !get()[key];
    localStorage.setItem(key, String(value));
    set({ [key]: value });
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
