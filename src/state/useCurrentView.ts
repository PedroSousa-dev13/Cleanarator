import { create } from "zustand";
import { VIEWS, type SectionId, type ViewId } from "./navigation";

interface CurrentViewState {
  current: ViewId;
  section: SectionId;
  setCurrent: (view: ViewId, section?: SectionId) => void;
}

export const useCurrentView = create<CurrentViewState>()((set) => ({
  current: "dashboard",
  section: "overview",
  setCurrent: (current, section) => {
    const sections = VIEWS[current].sections;
    set({
      current,
      section: (sections.find((s) => s.id === section) ?? sections[0]).id,
    });
  },
}));
