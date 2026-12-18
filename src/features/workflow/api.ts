import { invoke } from '@tauri-apps/api/core'
import { isDesktop } from '@/shared/lib/desktop'
import type { AssetRecord } from '@/shared/schemas/workflow'
import {
  parseWorkflow,
  outputSchemas,
  type Artifact,
  type NodeKind,
  type Provider,
  type RunRecord,
  type Workflow,
} from './model'

const previewKey = 'frame-studio.preview.workflows.v1'
export function errorMessage(error: unknown): string {
  if (error instanceof Error)
    return error.name === 'ZodError'
      ? '数据格式无效，请检查必填字段、镜头 ID、时长和工作流版本。'
      : error.message
  return typeof error === 'string' ? error : '操作失败，请重试。'
}
export async function listWorkflows(): Promise<Workflow[]> {
  if (isDesktop)
    return (await invoke<Workflow[]>('list_workflows')).map((w) =>
      parseWorkflow(JSON.stringify(w)),
    )
  const data: unknown = JSON.parse(localStorage.getItem(previewKey) ?? '[]')
  if (!Array.isArray(data)) throw new Error('预览项目数据损坏，请导入备份')
  return data.map((w) => parseWorkflow(JSON.stringify(w)))
}
export async function saveWorkflow(workflow: Workflow): Promise<void> {
  const clean = parseWorkflow(JSON.stringify(workflow))
  if (isDesktop) return invoke('save_workflow', { workflow: clean })
  const previous = await listWorkflows()
  localStorage.setItem(
    previewKey,
    JSON.stringify([clean, ...previous.filter((w) => w.id !== clean.id)]),
  )
}
export const listProviders = (): Promise<Provider[]> =>
  isDesktop ? invoke('list_providers') : Promise.resolve([])
export const saveProvider = (
  provider: Provider,
  apiKey: string,
  clearKey: boolean,
): Promise<Provider> =>
  invoke('save_provider', { provider, apiKey: apiKey.trim() || null, clearKey })
export const saveProviders = (
  providers: Provider[],
  apiKey: string,
  sourceProviderId: string | null,
): Promise<Provider[]> =>
  invoke('save_providers', {
    providersToSave: providers,
    apiKey: apiKey.trim() || null,
    sourceProviderId,
  })
export const listProviderModels = (
  kind: Provider['kind'],
  baseUrl: string,
  apiKey: string,
  providerId: string | null,
): Promise<string[]> =>
  invoke('list_provider_models', {
    kind,
    baseUrl,
    apiKey: apiKey.trim() || null,
    providerId,
  })
export const removeProvider = (id: string): Promise<void> =>
  invoke('remove_provider', { id })
export const testProvider = (id: string): Promise<string> =>
  invoke('test_provider', { id })
export interface DeviceInfo {
  os: string
  cpu: string
  memoryGb: number | null
  gpus: { name: string; vendor: string; vramGb: number | null }[]
  notes: string[]
}
export const scanDevice = (): Promise<DeviceInfo> =>
  isDesktop
    ? invoke('scan_device')
    : Promise.reject(new Error('设备信息扫描仅在桌面应用中可用'))
export interface ComfyUiConfig {
  baseUrl: string
  workflowJson: string
}
export interface ComfyJob {
  promptId: string
  status: 'queued' | 'running' | 'succeeded' | 'failed'
  outputs: { filename: string; subfolder: string; mediaType: string }[]
  error: string
}
export const getComfyUiConfig = (): Promise<ComfyUiConfig> =>
  isDesktop
    ? invoke('get_comfyui_config')
    : Promise.resolve({ baseUrl: 'http://127.0.0.1:8188', workflowJson: '' })
export const saveComfyUiConfig = (config: ComfyUiConfig): Promise<void> =>
  invoke('save_comfyui_config', { config })
export const testComfyUiConnection = (): Promise<string> =>
  invoke('test_comfyui_connection')
export const queueComfyUiJob = (
  workflowJson: string,
  prompt: string,
  negativePrompt: string,
  workflowId: string,
  shotId: string,
): Promise<ComfyJob> =>
  invoke('queue_comfyui_job', {
    workflowJson,
    prompt,
    negativePrompt,
    workflowId,
    shotId,
  })
export interface ComfyJobRecord {
  workflowId: string
  shotId: string
  job: ComfyJob
}
export const listComfyUiJobs = (
  workflowId: string,
): Promise<ComfyJobRecord[]> =>
  isDesktop ? invoke('list_comfyui_jobs', { workflowId }) : Promise.resolve([])
export const getComfyUiJob = (promptId: string): Promise<ComfyJob> =>
  invoke('get_comfyui_job', { promptId })
export const listRuns = (workflowId: string): Promise<RunRecord[]> =>
  isDesktop ? invoke('list_runs', { workflowId }) : Promise.resolve([])
export const getRun = (id: string): Promise<RunRecord> =>
  invoke('get_run', { id })
export const startRun = (
  workflow: Workflow,
  target?: string,
): Promise<RunRecord> =>
  invoke('start_run', { workflow, target: target ?? null })
export const cancelRun = (id: string): Promise<void> =>
  invoke('cancel_run', { id })
export async function manualArtifact(
  kind: NodeKind,
  value: unknown,
): Promise<Artifact> {
  const clean = outputSchemas[kind].parse(value)
  if (isDesktop) return invoke('validate_artifact', { kind, value: clean })
  return {
    id: crypto.randomUUID(),
    kind,
    value: clean as Artifact['value'],
    source: 'manual',
    createdAt: Date.now(),
  }
}

export interface AssetFilter {
  projectId?: string | null
  kind?: AssetRecord['kind'] | null
  category?: AssetRecord['category'] | null
  favoriteOnly?: boolean
  minRating?: number
  query?: string
}

export const listAssets = (filter?: AssetFilter): Promise<AssetRecord[]> =>
  isDesktop
    ? invoke('list_assets', { filter: filter ?? null })
    : Promise.resolve([])

export const saveAssetBytes = (input: {
  projectId?: string | null
  kind: AssetRecord['kind']
  category: AssetRecord['category']
  mimeType: string
  bytes: number[]
  width?: number | null
  height?: number | null
  durationMs?: number | null
  tags?: string[]
  metadata?: Record<string, unknown>
}): Promise<AssetRecord> => invoke('save_asset_bytes', { input })

export const updateAssetMeta = (update: {
  id: string
  category?: AssetRecord['category']
  rating?: number
  isFavorite?: boolean
  tags?: string[]
}): Promise<AssetRecord> => invoke('update_asset_meta', { update })

export const deleteAsset = (id: string): Promise<boolean> =>
  invoke('delete_asset', { id })
