import { create } from 'zustand'

export type StudioMode = 'wizard' | 'canvas'

export interface ProjectStoreState {
  activeProjectId: string | null
  mode: StudioMode
  setActiveProject: (id: string | null) => void
  setMode: (mode: StudioMode) => void
}

export const useProjectStore = create<ProjectStoreState>((set) => ({
  activeProjectId: null,
  mode: 'canvas',
  setActiveProject: (id) => set({ activeProjectId: id }),
  setMode: (mode) => set({ mode }),
}))
