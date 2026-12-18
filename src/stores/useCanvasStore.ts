import { create } from 'zustand'
import * as api from '@/features/workflow/api'
import {
  applyRun,
  makeWorkflow,
  type RunRecord,
  type Workflow,
} from '@/features/workflow/model'

let saveQueue: Promise<unknown> = Promise.resolve()
const appliedRunIds = new Set<string>()

export interface CanvasStoreState {
  workflow: Workflow | null
  projects: Workflow[]
  error: string
  saveState: string
  runs: RunRecord[]
  activeRun: RunRecord | null
  starting: boolean
  history: {
    past: Workflow[]
    future: Workflow[]
  }
  selectedNodeIds: string[]
  selectedEdgeIds: string[]

  loadInitial: () => Promise<void>
  setError: (message: string) => void
  save: (target?: Workflow) => Promise<void>
  change: (next: Workflow, record?: boolean) => void
  checkpoint: () => void
  undo: (redo?: boolean) => void
  selectProject: (next: Workflow) => Promise<void>
  loadRuns: (workflowId: string) => Promise<void>
  run: (targetNodeId?: string) => Promise<void>
  stop: () => Promise<void>
  pollActiveRun: () => Promise<'running' | 'done' | 'error'>
  setSelection: (nodeIds: string[], edgeIds?: string[]) => void
}

export const useCanvasStore = create<CanvasStoreState>((set, get) => ({
  workflow: null,
  projects: [],
  error: '',
  saveState: '正在加载…',
  runs: [],
  activeRun: null,
  starting: false,
  history: { past: [], future: [] },
  selectedNodeIds: [],
  selectedEdgeIds: [],

  loadInitial: async () => {
    try {
      const items = await api.listWorkflows()
      const current = items[0] ?? makeWorkflow()
      set({
        projects: items,
        workflow: current,
        saveState: items.length ? '已保存到本机' : '尚未保存',
        error: '',
      })
    } catch (e: unknown) {
      set({
        error: api.errorMessage(e),
        saveState: '加载失败',
      })
    }
  },

  setError: (message) => set({ error: message }),

  save: (target) => {
    const w = target ?? get().workflow
    if (!w) return Promise.resolve()
    set({ saveState: '保存中…' })
    const task = saveQueue.catch(() => {}).then(() => api.saveWorkflow(w))
    saveQueue = task
    return task
      .then(() => {
        const latest = get().workflow
        set((state) => ({
          saveState:
            latest?.updatedAt === w.updatedAt
              ? '已保存到本机'
              : state.saveState,
          projects: [w, ...state.projects.filter((p) => p.id !== w.id)],
        }))
      })
      .catch((e: unknown) => {
        set({
          saveState: '保存失败',
          error: api.errorMessage(e),
        })
        throw e
      })
  },

  change: (next, record = true) => {
    const state = get()
    const busy = state.starting || state.activeRun?.status === 'running'
    if (busy) return
    const previous = state.workflow
    const updated: Workflow = { ...next, updatedAt: Date.now() }
    set({
      workflow: updated,
      saveState: '尚未保存',
      history:
        record && previous
          ? {
              past: [...state.history.past.slice(-39), previous],
              future: [],
            }
          : state.history,
    })
  },

  checkpoint: () => {
    const state = get()
    const busy = state.starting || state.activeRun?.status === 'running'
    if (busy || !state.workflow) return
    set({
      history: {
        past: [...state.history.past.slice(-39), state.workflow],
        future: [],
      },
    })
  },

  undo: (redo = false) => {
    const state = get()
    const busy = state.starting || state.activeRun?.status === 'running'
    if (busy || !state.workflow) return
    const stack = redo ? state.history.future : state.history.past
    const next = stack.at(-1)
    if (!next) return
    set({
      history: redo
        ? {
            past: [...state.history.past, state.workflow],
            future: stack.slice(0, -1),
          }
        : {
            past: stack.slice(0, -1),
            future: [...state.history.future, state.workflow],
          },
      workflow: { ...next, updatedAt: Date.now() },
      saveState: '尚未保存',
    })
  },

  selectProject: async (next) => {
    const state = get()
    const busy = state.starting || state.activeRun?.status === 'running'
    if (busy) return
    try {
      if (state.workflow) await get().save(state.workflow)
      set({
        workflow: next,
        history: { past: [], future: [] },
        activeRun: null,
        selectedNodeIds: [],
        selectedEdgeIds: [],
        error: '',
      })
    } catch {
      /* Keep current unsaved work visible. */
    }
  },

  loadRuns: async (workflowId) => {
    try {
      const items = await api.listRuns(workflowId)
      const running = items.find((r) => r.status === 'running') ?? null
      set({ runs: items, activeRun: running })
    } catch (e: unknown) {
      set({ error: api.errorMessage(e) })
    }
  },

  run: async (targetNodeId) => {
    const state = get()
    const busy = state.starting || state.activeRun?.status === 'running'
    if (!state.workflow || busy) return
    set({ starting: true, error: '' })
    try {
      const current = get().workflow!
      await get().save(current)
      const record = await api.startRun(current, targetNodeId)
      set((s) => ({
        activeRun: record,
        runs: [record, ...s.runs],
      }))
    } catch (e: unknown) {
      set({ error: api.errorMessage(e) })
    } finally {
      set({ starting: false })
    }
  },

  stop: async () => {
    const active = get().activeRun
    if (!active) return
    try {
      await api.cancelRun(active.id)
    } catch (e: unknown) {
      set({ error: api.errorMessage(e) })
    }
  },

  pollActiveRun: async () => {
    const active = get().activeRun
    if (!active || active.status !== 'running') return 'done'
    try {
      const run = await api.getRun(active.id)
      set((s) => ({
        activeRun: run,
        runs: [run, ...s.runs.filter((r) => r.id !== run.id)],
      }))
      if (run.status !== 'running') {
        if (!appliedRunIds.has(run.id)) {
          appliedRunIds.add(run.id)
          const current = get().workflow
          if (current?.id === run.workflowId) {
            set({
              workflow: { ...applyRun(current, run), updatedAt: Date.now() },
              history: { past: [], future: [] },
            })
          }
        }
        return 'done'
      }
      return 'running'
    } catch (e: unknown) {
      set({ error: api.errorMessage(e) })
      return 'error'
    }
  },

  setSelection: (nodeIds, edgeIds) =>
    set((state) => ({
      selectedNodeIds: nodeIds,
      selectedEdgeIds: edgeIds ?? state.selectedEdgeIds,
    })),
}))
