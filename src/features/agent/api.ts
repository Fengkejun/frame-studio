import { invoke } from '@tauri-apps/api/core'
import { isDesktop } from '@/shared/lib/desktop'
import type { Provider, Workflow } from '../workflow/model'
import type { VideoRequest, WulusaiVideoSettings } from '../workflow/mediaApi'
export interface Config {
  providerId: string
  video: {
    region: VideoRequest['region']
    resolution: VideoRequest['resolution']
    wulusai?: WulusaiVideoSettings | null
  } | null
  image: {
    baseUrl: string
    model: string
    size: string
    quality: string
    budgetReservationMicroUsd: number
  } | null
  budgetMicroUsd: number
  autoSearchSkills: boolean
}
export interface Plan {
  title: string
  summary: string
  storyDuration: number
  duration: number
  shotCount: number
  production: Workflow['production']
  steps: string[]
  skillIds: string[]
  skillSearchQuery: string
  generationMode: 'text' | 'frame'
}
export interface Session {
  id: string
  workflowId: string
  request: {
    goal: string
    config: Config
    referenceVersionId: string | null
    parentId: string | null
    scriptOnly: boolean
    mode?: '' | 'short' | 'series'
  }
  provider: Provider
  status: string
  message: string
  plan: Plan | null
  events: { tool: string; status: string; message: string; createdAt: number }[]
  cursor: number
  imageJobId: string | null
  videoJobId: string | null
  videoVersionId: string | null
  referenceVersionId: string | null
  outputPath: string | null
  createdAt: number
  updatedAt: number
  series?: SeriesState | null
  history?: {
    title: string | null
    pinned: boolean
    archivedAt: number | null
    deletedAt: number | null
  }
}
export interface SeriesCharacter {
  name: string
  role: string
  appearance: string
  prompt: string
  versionId: string | null
  imageJobId: string | null
  locked: boolean
  appearsIn?: number[]
}
export interface SeriesState {
  focus: string
  completed: string[]
  episodeIndex: number
  episodeCount: number
  segment: number
  coversEnding: boolean
  note: string
  intent: string
  series: {
    title?: string
    logline?: string
    content?: string
    episodes?: { index: number; title: string; outline: string }[]
  } | null
  episodes: {
    index: number
    title: string
    content: string
    characters?: string[]
  }[]
  characters: SeriesCharacter[]
  storyboard: { shots?: { id: string; title: string; description: string; duration: number; camera: string; dialogue: string }[] } | null
  keyframeVersionId: string | null
  keyframeJobId?: string | null
}
export const stages = [
  ['series_script', '整体剧本'],
  ['episode_scripts', '分集剧本'],
  ['character_lock', '角色三视图'],
  ['storyboard', '当前集分镜'],
  ['keyframes', '关键画面'],
  ['video', '视频片段'],
] as const
export const stageLabel = (id: string) =>
  stages.find(([key]) => key === id)?.[1] ?? id
export const decide = (
  id: string,
  action: 'continue' | 'next_segment' | 'revise' | 'finish_lock' | 'resume_media',
  stage?: string,
  note?: string,
): Promise<Session> =>
  invoke('decide_agent', {
    id,
    action,
    stage: stage ?? null,
    note: note ?? null,
  })
export type HistoryView = 'active' | 'archived' | 'deleted'
export type HistoryAction =
  | 'rename'
  | 'pin'
  | 'unpin'
  | 'archive'
  | 'unarchive'
  | 'trash'
  | 'restore'
  | 'purge'
export const sessionTitle = (s: Session) =>
  s.history?.title ?? s.plan?.title ?? s.request.goal
export const historyView = (s: Session): HistoryView =>
  s.history?.deletedAt
    ? 'deleted'
    : s.history?.archivedAt
      ? 'archived'
      : 'active'
export const statusNames: Record<string, string> = {
  running: '制作中',
  stopping: '正在停止',
  succeeded: '已完成',
  paused: '需要处理',
  awaiting: '等待确认',
  stopped: '已停止',
  interrupted: '已中断',
}
export interface Skill {
  id: string
  name: string
  description: string
  source: string
  sha256: string
  enabled: boolean
}
export interface RemoteSkill {
  repository: string
  path: string
  sha: string
  name: string
}
export const getConfig = (): Promise<Config | null> =>
  isDesktop ? invoke('get_agent_config') : Promise.resolve(null)
export const saveConfig = (config: Config): Promise<void> =>
  invoke('save_agent_config', { config })
export const listSessions = (): Promise<Session[]> =>
  isDesktop ? invoke('list_agent_sessions') : Promise.resolve([])
export const getSession = (id: string): Promise<Session> =>
  invoke('get_agent_session', { id })
export const start = (request: Session['request']): Promise<Session> =>
  invoke('start_agent', { request })
export const stop = (id: string): Promise<void> => invoke('stop_agent', { id })
export const resume = (id: string): Promise<Session> =>
  invoke('resume_agent', { id })
export const updateHistory = (
  id: string,
  action: Exclude<HistoryAction, 'purge'>,
  title?: string,
): Promise<Session> =>
  invoke('update_agent_history', { id, action, title: title ?? null })
export const purgeHistory = (id: string): Promise<void> =>
  invoke('purge_agent_history', { id, confirmed: true })
export const batchHistory = (
  ids: string[],
  action: 'restore' | 'purge',
): Promise<string[]> =>
  invoke('batch_agent_history', { ids, action, confirmed: true })
export interface Readiness {
  ready: boolean
  checks: {
    label: string
    status: 'ready' | 'warning' | 'error'
    message: string
  }[]
}
export const checkReadiness = (
  config: Config,
  scriptOnly: boolean,
  referenceVersionId: string | null,
  mode?: string,
): Promise<Readiness> =>
  invoke('check_agent_readiness', {
    config,
    scriptOnly,
    referenceVersionId,
    mode: mode ?? null,
  })
export const listSkills = (): Promise<Skill[]> =>
  isDesktop ? invoke('list_agent_skills') : Promise.resolve([])
export const toggleSkill = (id: string, enabled: boolean): Promise<void> =>
  invoke('set_agent_skill_enabled', { id, enabled })
export const searchSkills = (
  repository: string,
  query: string,
): Promise<RemoteSkill[]> =>
  invoke('search_agent_skills', { repository, query })
export const installSkill = (remote: RemoteSkill): Promise<Skill> =>
  invoke('install_agent_skill', { remote })
export const running = (s?: Session | null) =>
  !!s && ['running', 'stopping'].includes(s.status)
export const toolNames: Record<string, string> = {
  plan: '制作计划',
  write_story: '创作剧本',
  write_storyboard: '编排分镜',
  series_script: '整体剧本',
  episode_scripts: '分集剧本',
  character_lock: '角色三视图锁定',
  storyboard: '当前集分镜',
  keyframes: '关键画面',
  video: '视频片段',
  decision: '等待确认',
  generate_image: '生成首帧',
  generate_video: '生成视频',
  load_skills: '调用技能',
  search_skills: '搜索技能',
  install_skill: '安装技能',
  deliver: '交付结果',
  review: '检查视频文件',
  attention: '需要处理',
  recovery: '任务恢复',
}
