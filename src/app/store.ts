import { create } from 'zustand'

export type View = 'dashboard' | 'programs' | 'system' | 'developer' | 'report'

export interface AppState {
  currentView: View
  setCurrentView: (view: View) => void
}

export const useAppStore = create<AppState>((set) => ({
  currentView: 'dashboard',
  setCurrentView: (view) => set({ currentView: view })
}))