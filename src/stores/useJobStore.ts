import { create } from 'zustand'

export interface TrackedJob {
  id: string
  nodeId?: string
  shotId?: string
  kind:
    'llm' | 'comfy_image' | 'comfy_video' | 'comfy_audio' | 'ffmpeg' | 'vlm_qa'
  externalId?: string
  status:
    'queued' | 'running' | 'succeeded' | 'failed' | 'cancelled' | 'unknown'
  progress: number
  stageMessage: string
  previewDataUrl?: string
  outputAssetIds: string[]
  errorMessage: string
  updatedAt: number
}

export interface JobStoreState {
  jobs: Record<string, TrackedJob>
  upsertJob: (job: TrackedJob) => void
  setJobPreview: (jobId: string, previewDataUrl: string) => void
  clearFinished: () => void
}

export const useJobStore = create<JobStoreState>((set) => ({
  jobs: {},

  upsertJob: (job) =>
    set((state) => ({
      jobs: {
        ...state.jobs,
        [job.id]: {
          ...state.jobs[job.id],
          ...job,
        },
      },
    })),

  setJobPreview: (jobId, previewDataUrl) =>
    set((state) => {
      const existing = state.jobs[jobId]
      if (!existing) return state
      return {
        jobs: {
          ...state.jobs,
          [jobId]: { ...existing, previewDataUrl },
        },
      }
    }),

  clearFinished: () =>
    set((state) => ({
      jobs: Object.fromEntries(
        Object.entries(state.jobs).filter(
          ([, job]) => job.status === 'queued' || job.status === 'running',
        ),
      ),
    })),
}))
