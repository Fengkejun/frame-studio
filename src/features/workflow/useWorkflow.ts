import { useEffect } from 'react'
import { useCanvasStore } from '@/stores/useCanvasStore'
import { useProjectStore } from '@/stores/useProjectStore'

/**
 * Thin lifecycle wrapper around the Zustand `useCanvasStore`.
 * Preserves the controller API expected by `App.tsx` and `WorkflowPage.tsx`
 * while enabling direct store access for future Canvas Ops, Agent, and Wizard views.
 */
export function useWorkflow() {
  const workflow = useCanvasStore((s) => s.workflow)
  const projects = useCanvasStore((s) => s.projects)
  const error = useCanvasStore((s) => s.error)
  const saveState = useCanvasStore((s) => s.saveState)
  const runs = useCanvasStore((s) => s.runs)
  const activeRun = useCanvasStore((s) => s.activeRun)
  const starting = useCanvasStore((s) => s.starting)
  const history = useCanvasStore((s) => s.history)

  const loadInitial = useCanvasStore((s) => s.loadInitial)
  const setError = useCanvasStore((s) => s.setError)
  const save = useCanvasStore((s) => s.save)
  const change = useCanvasStore((s) => s.change)
  const checkpoint = useCanvasStore((s) => s.checkpoint)
  const undo = useCanvasStore((s) => s.undo)
  const selectProject = useCanvasStore((s) => s.selectProject)
  const loadRuns = useCanvasStore((s) => s.loadRuns)
  const run = useCanvasStore((s) => s.run)
  const stop = useCanvasStore((s) => s.stop)
  const pollActiveRun = useCanvasStore((s) => s.pollActiveRun)
  const setActiveProject = useProjectStore((s) => s.setActiveProject)

  const busy = starting || activeRun?.status === 'running'
  const workflowId = workflow?.id
  const activeId = activeRun?.id
  const activeStatus = activeRun?.status

  useEffect(() => {
    void loadInitial()
  }, [loadInitial])

  useEffect(() => {
    setActiveProject(workflowId ?? null)
  }, [workflowId, setActiveProject])

  useEffect(() => {
    if (!workflow) return
    const timer = setTimeout(() => {
      void save(workflow).catch(() => {})
    }, 500)
    return () => clearTimeout(timer)
  }, [workflow, save])

  useEffect(() => {
    if (!workflowId) return
    void loadRuns(workflowId)
  }, [workflowId, loadRuns])

  useEffect(() => {
    if (!activeId || activeStatus !== 'running') return
    let disposed = false
    let timer: ReturnType<typeof setTimeout>
    async function tick() {
      const outcome = await pollActiveRun()
      if (disposed) return
      if (outcome === 'running') {
        timer = setTimeout(() => {
          void tick()
        }, 700)
      } else if (outcome === 'error') {
        timer = setTimeout(() => {
          void tick()
        }, 2000)
      }
    }
    void tick()
    return () => {
      disposed = true
      clearTimeout(timer)
    }
  }, [activeId, activeStatus, pollActiveRun])

  return {
    workflow,
    projects,
    error,
    setError,
    saveState,
    save,
    change,
    selectProject,
    history,
    undo,
    checkpoint,
    run,
    runs,
    activeRun,
    busy,
    stop,
  }
}
