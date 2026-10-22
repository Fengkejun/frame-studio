import { convertFileSrc, invoke } from '@tauri-apps/api/core'
import { isDesktop } from '@/shared/lib/desktop'
import {
  defaultRelayModel,
  getVideoModel,
  wanVideoModel,
  videoRatiosFor,
  type VideoMode,
  type VideoResolution,
} from './videoModels'

export interface ShotContext {
  workflowId: string
  nodeId: string
  artifactId: string
  shotId: string
}
export interface ImageAsset {
  assetId: string
  versionId: string
  name: string
  width: number
  height: number
  bytes: number
  createdAt: number
  source: 'import' | 'comfyui' | 'openai'
  context: ShotContext | null
  jobId: string | null
  fileName: string
}
export interface FirstFrame {
  context: ShotContext
  versionId: string
}
export interface RoleReference {
  workflowId: string
  roleName: string
  versionId: string
}
export interface ImageRequest {
  context: ShotContext
  baseUrl: string
  checkpoint: string
  positive: string
  negative: string
  width: number
  height: number
  steps: number
  seed: number
  count: number
  preset?: 'sd' | 'flux1-dev-fp8'
  workflowJson?: string
  outputNodeId?: string
  referenceVersionId?: string | null
}
export interface ImageJob {
  id: string
  request: ImageRequest
  promptId: string | null
  status: string
  message: string
  createdAt: number
  updatedAt: number
  assetIds: string[]
}
export interface ComfyModelProgress {
  modelId: string
  status: string
  completed: number
  total: number
}
export interface ComfyModelEntry {
  id: string
  name: string
  kind: string
  fileName: string
  bytes: number
  pageUrl: string
  license: string
  note: string
  installedBytes: number | null
  partialBytes: number
}
export interface ComfyModelCatalog {
  directory: string | null
  availableBytes: number | null
  models: ComfyModelEntry[]
  active: ComfyModelProgress | null
}
export interface CloudImageRequest {
  context: ShotContext
  baseUrl: string
  model: 'gpt-image-2' | 'gpt-image-2.5-flare' | 'gpt-image-2.5-sunburst'
  positive: string
  negative: string
  size: '1024x1024' | '1024x1536' | '1536x1024'
  quality: 'low' | 'medium' | 'high'
  budgetReservationMicroUsd: number
  referenceVersionId?: string | null
}
export interface CloudImageJob {
  id: string
  request: CloudImageRequest
  status: string
  message: string
  createdAt: number
  updatedAt: number
  assetIds: string[]
  estimatedCostMicroUsd: number
  resultUrl?: string | null
}
export type BatchRequest =
  | { kind: 'cloud'; request: CloudImageRequest }
  | { kind: 'comfy'; request: ImageRequest }
  | { kind: 'video'; request: VideoRequest }
export interface ImageBatch {
  id: string
  workflowId: string
  status: string
  createdAt: number
  updatedAt: number
  items: {
    request: BatchRequest
    jobId: string
    previousJobIds: string[]
    status: string
    message: string
    assetIds: string[]
  }[]
}
export const startImageBatch = (
  requests: BatchRequest[],
): Promise<ImageBatch> => invoke('start_image_batch', { requests })
export const startVideoBatch = (
  requests: VideoRequest[],
): Promise<ImageBatch> => invoke('start_video_batch', { requests })
export const listImageBatches = (workflowId: string): Promise<ImageBatch[]> =>
  isDesktop ? invoke('list_image_batches', { workflowId }) : Promise.resolve([])
export const pauseImageBatch = (id: string): Promise<void> =>
  invoke('pause_image_batch', { id })
export const resumeImageBatch = (id: string): Promise<void> =>
  invoke('resume_image_batch', { id })
export const retryImageBatchItem = (id: string, index: number): Promise<void> =>
  invoke('retry_image_batch_item', { id, index })
export const skipUnknownImageBatchItem = (
  id: string,
  index: number,
): Promise<void> => invoke('skip_unknown_image_batch_item', { id, index })
export interface MediaBudget {
  limitMicroUsd: number | null
  reservedMicroUsd: number
}
export interface ConnectionCheck {
  status:
    | 'connected'
    | 'model_not_listed'
    | 'auth_failed'
    | 'rate_limited'
    | 'unavailable'
    | 'invalid_response'
  message: string
  modelListed: boolean | null
}
export interface VideoRequest {
  sequence?: { shotIds: string[] } | null
  wulusai?: WulusaiVideoSettings | null
  context: ShotContext
  firstFrameVersionId: string
  region: 'singapore' | 'beijing'
  prompt: string
  negativePrompt: string
  duration: number
  resolution: VideoResolution
}
export interface WulusaiVideoSettings {
  baseUrl: string
  model: string
  mode: VideoMode
  ratio: string | null
  budgetReservationMicroUsd: number
}
export const defaultVideoRelay = (): WulusaiVideoSettings => ({
  baseUrl: 'https://api.wulusai.com',
  model: defaultRelayModel.id,
  mode: defaultRelayModel.defaultMode,
  ratio: null,
  budgetReservationMicroUsd: 1_000_000,
})
export const videoModelFor = (request: Pick<VideoRequest, 'wulusai'>) =>
  request.wulusai ? getVideoModel(request.wulusai.model) : wanVideoModel
export const videoMinimumDuration = (request: Pick<VideoRequest, 'wulusai'>) =>
  videoModelFor(request).duration.min
export const videoMaximumDuration = (request: Pick<VideoRequest, 'wulusai'>) =>
  videoModelFor(request).duration.max
export const videoPromptRequired = (request: Pick<VideoRequest, 'wulusai'>) =>
  request.wulusai?.mode !== 'frame' ||
  !videoModelFor(request).framePromptOptional
export function videoResolutions(
  settings?: WulusaiVideoSettings | null,
): VideoResolution[] {
  return videoModelFor({ wulusai: settings }).resolutions
}
// Only normalize when the user changes service/model or builds a batch snapshot.
// Persisted jobs retain their original request parameters during recovery.
export function normalizeVideoRequest(request: VideoRequest): VideoRequest {
  const model = videoModelFor(request)
  const settings = request.wulusai
  const mode =
    settings && model.modes.includes(settings.mode)
      ? settings.mode
      : model.defaultMode
  return {
    ...request,
    duration: Math.min(
      model.duration.max,
      Math.max(model.duration.min, request.duration),
    ),
    resolution: model.resolutions.includes(request.resolution)
      ? request.resolution
      : model.defaultResolution,
    wulusai: settings
      ? {
          ...settings,
          mode,
          ratio:
            settings.ratio &&
            videoRatiosFor(model, mode).includes(settings.ratio)
              ? settings.ratio
              : null,
        }
      : settings,
  }
}
export interface VideoJob {
  id: string
  request: VideoRequest
  taskId: string | null
  status: string
  message: string
  createdAt: number
  updatedAt: number
  assetId: string | null
  estimatedCostMicroUsd: number
}
export interface VideoAsset {
  sequence?: { shotIds: string[] } | null
  assetId: string
  versionId: string
  context: ShotContext
  firstFrameVersionId: string
  jobId: string
  duration: number
  resolution: string
  bytes: number
  createdAt: number
  fileName: string
  metadata: {
    durationMs: number
    width: number
    height: number
    fps: number
    codec: string
  } | null
  source: string
  name: string | null
}
export interface SelectedVideo {
  context: ShotContext
  versionId: string
}
export interface FrameCrop {
  x: number
  y: number
  w: number
  h: number
}
export interface TimelineClip {
  versionId: string
  trimStartMs: number
  trimEndMs: number
  caption: string
  crop?: FrameCrop
}
export interface VoiceCue {
  clipVersionId: string
  sourceStartMs: number
  sourceEndMs: number
}
export interface Composition {
  fit?: 'contain' | 'cover' | 'blur'
  voiceCues?: VoiceCue[]
  workflowId: string
  clips: TimelineClip[]
  aspect: '9:16' | '16:9' | '1:1'
  resolution: 720 | 1080
  quality: 'compact' | 'balanced' | 'high'
  musicVersionId: string | null
  voiceVersionId: string | null
  voiceStartMs: number
  effects: TimelineEffects
  musicVolume: number
  subtitleVersionId: string | null
  subtitleFormat: 'none' | 'srt' | 'vtt'
  subtitleText: string
}
export interface TimelineEffects {
  transition: 'none' | 'fade' | 'fadeblack'
  transitionDurationMs: number
  musicFadeInMs: number
  musicFadeOutMs: number
  voiceFadeInMs: number
  voiceFadeOutMs: number
}
export interface AudioAsset {
  versionId: string
  workflowId: string
  name: string
  fileName: string
  bytes: number
  durationMs: number
  createdAt: number
}
export interface SpeechRequest {
  workflowId: string
  baseUrl: string
  model: string
  input: string
  voice: string
  speed: number
  responseFormat?: 'wav' | 'mp3'
  instructions?: string
  voiceCatalogId?: string | null
  budgetReservationMicroUsd: number
}
export interface SpeechJob {
  id: string
  request: SpeechRequest
  status: string
  message: string
  createdAt: number
  updatedAt: number
  assetId: string | null
  estimatedCostMicroUsd: number
}
export const isSpeechRunning = (job: SpeechJob) =>
  ['submitting', 'saving'].includes(job.status)
export const speechKeyStatus = (baseUrl: string): Promise<boolean> =>
  isDesktop ? invoke('speech_key_status', { baseUrl }) : Promise.resolve(false)
export const saveSpeechKey = (baseUrl: string, apiKey: string): Promise<void> =>
  invoke('save_speech_key', { baseUrl, apiKey })
export const clearSpeechKey = (baseUrl: string): Promise<void> =>
  invoke('clear_speech_key', { baseUrl })
export const checkSpeechConnection = (
  baseUrl: string,
  model: string,
): Promise<ConnectionCheck> =>
  invoke('check_speech_connection', { baseUrl, model })
export interface SpeechVoice {
  id: string
  name: string
  locale: string
  gender: string
  description?: string
}
export interface SpeechVoiceCatalog {
  id: string
  baseUrl: string
  model: string
  source: 'official_live' | 'official_documentation_snapshot'
  sourceUrl: string
  checkedAt: string
  expiresAt: number
  voices: SpeechVoice[]
}
export const listSpeechVoices = (
  baseUrl: string,
  model: string,
): Promise<SpeechVoiceCatalog> =>
  invoke('list_speech_voices', { baseUrl, model })
export const listSpeechJobs = (workflowId: string): Promise<SpeechJob[]> =>
  isDesktop ? invoke('list_speech_jobs', { workflowId }) : Promise.resolve([])
export const startSpeechJob = (request: SpeechRequest): Promise<SpeechJob> =>
  invoke('start_speech_job', { request })
export const audioPreview = (versionId: string): Promise<string> =>
  invoke('audio_preview', { versionId })
export interface AudioWaveform {
  versionId: string
  durationMs: number
  peaks: number[]
}
export const getAudioWaveform = (versionId: string): Promise<AudioWaveform> =>
  invoke('get_audio_waveform', { versionId })
export interface ExportJob {
  id: string
  workflowId: string
  draft: Composition
  outputPath: string
  coverPath: string | null
  status: string
  progress: number
  message: string
  createdAt: number
  updatedAt: number
}
export interface ExportToolsStatus {
  ffmpeg: boolean
  ffprobe: boolean
  h264: boolean
  aac: boolean
  subtitles: boolean
  transitions: boolean
  audioFades: boolean
  ready: boolean
  message: string
}
export const isVideoRunning = (j: VideoJob) =>
  ['submitting', 'queued', 'running', 'downloading'].includes(j.status)
export const isImageRunning = (j: ImageJob) =>
  ['submitting', 'waiting', 'downloading'].includes(j.status)
export const isCloudImageRunning = (j: CloudImageJob) =>
  ['submitting', 'saving'].includes(j.status)
export const sameShot = (a: ShotContext | null, b: ShotContext | null) =>
  !!a &&
  !!b &&
  a.workflowId === b.workflowId &&
  a.nodeId === b.nodeId &&
  a.artifactId === b.artifactId &&
  a.shotId === b.shotId
export const listImageAssets = (): Promise<ImageAsset[]> =>
  isDesktop ? invoke('list_image_assets') : Promise.resolve([])
export const listFirstFrames = (workflowId: string): Promise<FirstFrame[]> =>
  isDesktop ? invoke('list_first_frames', { workflowId }) : Promise.resolve([])
export const listRoleReferences = (
  workflowId: string,
): Promise<RoleReference[]> =>
  isDesktop
    ? invoke('list_role_references', { workflowId })
    : Promise.resolve([])
export const setRoleReference = (
  workflowId: string,
  roleName: string,
  versionId: string,
): Promise<void> =>
  invoke('set_role_reference', { workflowId, roleName, versionId })
export const listImageJobs = (workflowId: string): Promise<ImageJob[]> =>
  isDesktop ? invoke('list_image_jobs', { workflowId }) : Promise.resolve([])
export const imageSettings = (): Promise<ImageRequest | null> =>
  isDesktop ? invoke('image_settings') : Promise.resolve(null)
export const imagePreview = (versionId: string): Promise<string> =>
  invoke('image_preview', { versionId })
export const testComfy = (baseUrl: string): Promise<string[]> =>
  invoke('test_comfy', { baseUrl })
export const getComfyModelCatalog = (): Promise<ComfyModelCatalog> =>
  invoke('get_comfy_model_catalog')
export const chooseComfyModelsDirectory = (): Promise<string | null> =>
  invoke('choose_comfy_models_directory')
export const downloadComfyModel = (
  modelId: string,
  hfToken: string,
): Promise<void> => invoke('download_comfy_model', { modelId, hfToken })
export const pauseComfyModelDownload = (): Promise<void> =>
  invoke('pause_comfy_model_download')
export const startImageJob = (request: ImageRequest): Promise<ImageJob> =>
  invoke('start_image_job', { request })
export const resumeImageJob = (id: string): Promise<void> =>
  invoke('resume_image_job', { id })
export const pauseImageJob = (id: string): Promise<void> =>
  invoke('pause_image_job', { id })
export const DEFAULT_CLOUD_IMAGE_BASE_URL = 'https://api.openai.com/v1'
export const cloudImageBaseUrlStorageKey = 'frame-studio.cloud-image-base-url'
export function savedCloudImageBaseUrl(): string {
  try {
    return (
      localStorage.getItem(cloudImageBaseUrlStorageKey) ||
      DEFAULT_CLOUD_IMAGE_BASE_URL
    )
  } catch {
    return DEFAULT_CLOUD_IMAGE_BASE_URL
  }
}
export const cloudImageKeyStatus = (baseUrl?: string): Promise<boolean> =>
  isDesktop
    ? invoke('cloud_image_key_status', { baseUrl })
    : Promise.resolve(false)
export const saveCloudImageKey = (
  apiKey: string,
  baseUrl: string,
): Promise<void> => invoke('save_cloud_image_key', { apiKey, baseUrl })
export const clearCloudImageKey = (baseUrl: string): Promise<void> =>
  invoke('clear_cloud_image_key', { baseUrl })
export const checkCloudImageConnection = (
  model: CloudImageRequest['model'],
  baseUrl: string,
): Promise<ConnectionCheck> =>
  invoke('check_cloud_image_connection', { model, baseUrl })
export const getMediaBudget = (workflowId: string): Promise<MediaBudget> =>
  isDesktop
    ? invoke('get_media_budget', { workflowId })
    : Promise.resolve({ limitMicroUsd: null, reservedMicroUsd: 0 })
export const setMediaBudget = (
  workflowId: string,
  limitMicroUsd: number | null,
): Promise<MediaBudget> =>
  invoke('set_media_budget', { workflowId, limitMicroUsd })
export function formatUsd(microUsd: number): string {
  return `$${(microUsd / 1_000_000).toFixed(6).replace(/(\.\d{2}\d*?)0+$/, '$1')}`
}
export function videoEstimateMicroUsd(
  region: VideoRequest['region'],
  resolution: VideoRequest['resolution'],
  duration: number,
  wulusai?: WulusaiVideoSettings | null,
): number {
  if (wulusai) return wulusai.budgetReservationMicroUsd
  // Preview of the Rust budget tariff, checked against Model Studio on 2026-09-28.
  const rates = {
    beijing: { '720P': 86_012, '1080P': 143_353 },
    singapore: { '720P': 100_000, '1080P': 150_000 },
  }
  return resolution === '720P' || resolution === '1080P'
    ? rates[region][resolution] * duration
    : 0
}
export const wulusaiVideoKeyStatus = (baseUrl: string): Promise<boolean> =>
  isDesktop
    ? invoke('wulusai_video_key_status', { baseUrl })
    : Promise.resolve(false)
export const saveWulusaiVideoKey = (
  baseUrl: string,
  apiKey: string,
): Promise<void> => invoke('save_wulusai_video_key', { baseUrl, apiKey })
export const clearWulusaiVideoKey = (baseUrl: string): Promise<void> =>
  invoke('clear_wulusai_video_key', { baseUrl })
export const checkWulusaiVideoConnection = (
  baseUrl: string,
  model: string,
): Promise<ConnectionCheck> =>
  invoke('check_wulusai_video_connection', { baseUrl, model })
export const listCloudImageJobs = (
  workflowId: string,
): Promise<CloudImageJob[]> =>
  isDesktop
    ? invoke('list_cloud_image_jobs', { workflowId })
    : Promise.resolve([])
export const startCloudImageJob = (
  request: CloudImageRequest,
): Promise<CloudImageJob> => invoke('start_cloud_image_job', { request })
export const recoverCloudImageJob = (
  id: string,
  resultUrl?: string,
): Promise<CloudImageJob> =>
  invoke('recover_cloud_image_job', { id, resultUrl: resultUrl ?? null })
export const videoKeyStatus = (
  region: VideoRequest['region'],
): Promise<boolean> =>
  isDesktop ? invoke('video_key_status', { region }) : Promise.resolve(false)
export const saveVideoKey = (
  region: VideoRequest['region'],
  apiKey: string,
): Promise<void> => invoke('save_video_key', { region, apiKey })
export const clearVideoKey = (region: VideoRequest['region']): Promise<void> =>
  invoke('clear_video_key', { region })
export const checkVideoConnection = (
  region: VideoRequest['region'],
): Promise<ConnectionCheck> => invoke('check_video_connection', { region })
export const listVideoJobs = (workflowId: string): Promise<VideoJob[]> =>
  isDesktop ? invoke('list_video_jobs', { workflowId }) : Promise.resolve([])
export const startVideoJob = (request: VideoRequest): Promise<VideoJob> =>
  invoke('start_video_job', { request })
export const resumeVideoJob = (id: string): Promise<void> =>
  invoke('resume_video_job', { id })
export const pauseVideoJob = (id: string): Promise<void> =>
  invoke('pause_video_job', { id })
export const listVideoAssets = (workflowId: string): Promise<VideoAsset[]> =>
  isDesktop ? invoke('list_video_assets', { workflowId }) : Promise.resolve([])
export const videoPreview = (versionId: string): Promise<string> =>
  invoke<string>('video_preview', { versionId }).then(convertFileSrc)
export const saveVideoCopy = (
  versionId: string,
  outputPath: string,
): Promise<void> => invoke('save_video_copy', { versionId, outputPath })
export const importVideo = (
  context: ShotContext,
  firstFrameVersionId: string,
): Promise<VideoAsset | null> =>
  invoke('import_video', { context, firstFrameVersionId })
export const listSelectedVideos = (
  workflowId: string,
): Promise<SelectedVideo[]> =>
  isDesktop
    ? invoke('list_selected_videos', { workflowId })
    : Promise.resolve([])
export const selectVideo = (
  context: ShotContext,
  versionId: string,
): Promise<void> => invoke('select_video', { context, versionId })
export const getComposition = (
  workflowId: string,
): Promise<Composition | null> =>
  isDesktop ? invoke('get_composition', { workflowId }) : Promise.resolve(null)
export const saveComposition = (draft: Composition): Promise<void> =>
  invoke('save_composition', { draft })
export const listAudioAssets = (workflowId: string): Promise<AudioAsset[]> =>
  isDesktop ? invoke('list_audio_assets', { workflowId }) : Promise.resolve([])
export const listExportJobs = (workflowId: string): Promise<ExportJob[]> =>
  isDesktop ? invoke('list_export_jobs', { workflowId }) : Promise.resolve([])
export const exportPreview = async (id: string): Promise<string> =>
  convertFileSrc(await invoke<string>('export_preview', { id }))
export const chooseExportPath = (): Promise<string | null> =>
  invoke('choose_export_path')
export const startExport = (
  draft: Composition,
  outputPath: string,
): Promise<ExportJob> => invoke('start_export', { draft, outputPath })
export const cancelExport = (id: string): Promise<void> =>
  invoke('cancel_export', { id })
export const checkExportTools = (): Promise<ExportToolsStatus> =>
  invoke('check_export_tools')
export async function importAudio(
  workflowId: string,
  file: File,
): Promise<AudioAsset> {
  if (file.size > 20 * 1024 * 1024) throw new Error('音频不能超过 20 MB')
  return invoke('import_audio', {
    workflowId,
    name: file.name,
    bytes: Array.from(new Uint8Array(await file.arrayBuffer())),
  })
}
export const selectFirstFrame = (
  context: ShotContext,
  versionId: string,
): Promise<void> => invoke('select_first_frame', { context, versionId })
export async function importImage(file: File): Promise<ImageAsset> {
  if (file.size > 20 * 1024 * 1024) throw new Error('图片不能超过 20 MB')
  return invoke('import_image', {
    name: file.name,
    bytes: Array.from(new Uint8Array(await file.arrayBuffer())),
  })
}

export interface SubtitleCue {
  startMs: number
  endMs: number
  text: string
}
export interface SubtitleAsset {
  versionId: string
  workflowId: string
  sourceAudioVersionId: string
  parentVersionId: string | null
  cues: SubtitleCue[]
  createdAt: number
}
export interface TranscriptionRequest {
  workflowId: string
  sourceAudioVersionId: string
  baseUrl: string
  model: string
  budgetReservationMicroUsd: number
}
export interface TranscriptionJob {
  id: string
  request: TranscriptionRequest
  status: string
  message: string
  createdAt: number
  updatedAt: number
  assetId: string | null
  estimatedCostMicroUsd: number
}
export const isTranscriptionRunning = (job: TranscriptionJob) =>
  ['submitting', 'saving'].includes(job.status)
export const transcriptionKeyStatus = (baseUrl: string): Promise<boolean> =>
  isDesktop
    ? invoke('transcription_key_status', { baseUrl })
    : Promise.resolve(false)
export const saveTranscriptionKey = (
  baseUrl: string,
  apiKey: string,
): Promise<void> => invoke('save_transcription_key', { baseUrl, apiKey })
export const clearTranscriptionKey = (baseUrl: string): Promise<void> =>
  invoke('clear_transcription_key', { baseUrl })
export const checkTranscriptionConnection = (
  baseUrl: string,
  model: string,
): Promise<ConnectionCheck> =>
  invoke('check_transcription_connection', { baseUrl, model })
export const listTranscriptionJobs = (
  workflowId: string,
): Promise<TranscriptionJob[]> =>
  isDesktop
    ? invoke('list_transcription_jobs', { workflowId })
    : Promise.resolve([])
export const startTranscriptionJob = (
  request: TranscriptionRequest,
): Promise<TranscriptionJob> => invoke('start_transcription_job', { request })
export const listSubtitleAssets = (
  workflowId: string,
): Promise<SubtitleAsset[]> =>
  isDesktop
    ? invoke('list_subtitle_assets', { workflowId })
    : Promise.resolve([])
export const saveSubtitleVersion = (
  workflowId: string,
  parentVersionId: string,
  cues: SubtitleCue[],
): Promise<SubtitleAsset> =>
  invoke('save_subtitle_version', { workflowId, parentVersionId, cues })
export const getSubtitleSrt = (
  versionId: string,
  offsetMs = 0,
  timelineDurationMs: number | null = null,
): Promise<string> =>
  invoke('get_subtitle_srt', { versionId, offsetMs, timelineDurationMs })
