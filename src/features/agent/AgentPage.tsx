import { useEffect, useRef, useState } from 'react'
import { isDesktop } from '@/shared/lib/desktop'
import * as workflowApi from '../workflow/api'
import * as media from '../workflow/mediaApi'
import type { Provider, Workflow } from '../workflow/model'
import { withSavedVideoSettings } from '../workflow/videoPreferences'
import { AssetImage } from '../workflow/AssetImage'
import { AgentSettings } from './AgentSettings'
import { SkillsPanel } from './SkillsPanel'
import { CreationHistory } from './CreationHistory'
import * as api from './api'
import './agent.css'

function defaultConfig(providers: Provider[]): api.Config {
  const saved = withSavedVideoSettings({
    context: {
      workflowId: 'agent',
      nodeId: 'agent',
      artifactId: 'agent',
      shotId: 'agent',
    },
    firstFrameVersionId: '',
    region: 'singapore',
    resolution: '720P',
    duration: 12,
    prompt: '',
    negativePrompt: '',
  })
  return {
    providerId: providers[0]?.id ?? '',
    video: {
      region: saved.region,
      resolution: saved.resolution,
      wulusai: saved.wulusai ?? null,
    },
    image: null,
    budgetMicroUsd: 2000000,
    autoSearchSkills: true,
  }
}
export function AgentPage({
  onModels,
  onCanvas,
  modelsRevision,
}: {
  onModels: () => void
  onCanvas: (id?: string) => void
  modelsRevision: number
}) {
  const [providers, setProviders] = useState<Provider[]>([])
  const [config, setConfig] = useState<api.Config>(() => defaultConfig([]))
  const [sessions, setSessions] = useState<api.Session[]>([])
  const [selected, setSelected] = useState('')
  const [historyView, setHistoryView] = useState<api.HistoryView>('active')
  const [goal, setGoal] = useState(() => {
    try {
      return (localStorage.getItem('frame-studio.agent-draft') ?? '').slice(
        0,
        5000,
      )
    } catch {
      return ''
    }
  })
  const [referenceId, setReferenceId] = useState<string | null>(null)
  const [creationMode, setCreationMode] = useState<'series' | 'short' | 'script'>(
    'series',
  )
  const [showSettings, setShowSettings] = useState(false)
  const [showSkills, setShowSkills] = useState(false)
  const [busy, setBusy] = useState(false)
  const [loading, setLoading] = useState(true)
  const [error, setError] = useState('')
  const [notice, setNotice] = useState('')
  const [readiness, setReadiness] = useState<{
    key: string
    report: api.Readiness
  } | null>(null)
  const [workflow, setWorkflow] = useState<Workflow | null>(null)
  const [videoPreview, setVideoPreview] = useState<{
    versionId: string
    url: string
  } | null>(null)
  const conversation = useRef<HTMLDivElement>(null)
  const fileInput = useRef<HTMLInputElement>(null)
  const current = sessions.find((s) => s.id === selected)
  const readOnlyHistory = !!current && api.historyView(current) !== 'active'
  const active = sessions.some(api.running)
  const reference = referenceId ?? current?.referenceVersionId ?? null
  const readinessKey = JSON.stringify([config, creationMode, reference])
  const readinessReport =
    readiness?.key === readinessKey ? readiness.report : null
  async function checkReadiness() {
    const report = await api.checkReadiness(
      config,
      creationMode === 'script',
      reference,
      creationMode === 'series' ? 'series' : 'short',
    )
    setReadiness({ key: readinessKey, report })
    return report
  }
  useEffect(() => {
    try {
      localStorage.setItem('frame-studio.agent-draft', goal)
    } catch {
      /* Keep the editor usable if preferences are blocked. */
    }
  }, [goal])
  useEffect(() => {
    let alive = true
    void Promise.all([
      workflowApi.listProviders(),
      api.getConfig(),
      api.listSessions(),
    ])
      .then(([providers, saved, sessions]) => {
        if (!alive) return
        setProviders(providers)
        setConfig(saved ?? defaultConfig(providers))
        setSessions(sessions)
        setSelected(
          (previous) =>
            previous ||
            sessions.find((s) => api.historyView(s) === 'active')?.id ||
            '',
        )
      })
      .catch((e) => {
        if (alive) setError(workflowApi.errorMessage(e))
      })
      .finally(() => {
        if (alive) setLoading(false)
      })
    return () => {
      alive = false
    }
  }, [modelsRevision])
  const pollingIds = sessions
    .filter(api.running)
    .map((s) => s.id)
    .join(',')
  useEffect(() => {
    if (!pollingIds) return
    let disposed = false
    let timer: ReturnType<typeof setTimeout>
    async function poll() {
      try {
        const next = await Promise.all(
          pollingIds.split(',').map(api.getSession),
        )
        if (!disposed)
          setSessions((old) =>
            old.map((s) => {
              const n = next.find((n) => n.id === s.id)
              // An in-flight progress poll must not undo a just-saved history edit.
              return n ? { ...n, history: s.history ?? n.history } : s
            }),
          )
      } catch (e) {
        if (!disposed) setError(workflowApi.errorMessage(e))
      }
      if (!disposed) timer = setTimeout(() => void poll(), 1000)
    }
    timer = setTimeout(() => void poll(), 500)
    return () => {
      disposed = true
      clearTimeout(timer)
    }
  }, [pollingIds])
  useEffect(() => {
    let alive = true
    if (!current?.workflowId) return
    void workflowApi
      .listWorkflows()
      .then((items) => {
        if (alive)
          setWorkflow(items.find((w) => w.id === current.workflowId) ?? null)
      })
      .catch((e) => {
        if (alive) setError(workflowApi.errorMessage(e))
      })
    return () => {
      alive = false
    }
  }, [current?.workflowId, current?.updatedAt])
  useEffect(() => {
    let alive = true
    if (current?.videoVersionId)
      void media
        .videoPreview(current.videoVersionId)
        .then((url) => {
          if (alive)
            setVideoPreview({ versionId: current.videoVersionId!, url })
        })
        .catch((e) => {
          if (alive) setError(workflowApi.errorMessage(e))
        })
    return () => {
      alive = false
    }
  }, [current?.videoVersionId])
  useEffect(() => {
    if (conversation.current && api.running(current))
      conversation.current.scrollTop = conversation.current.scrollHeight
  }, [current?.events.length, current])
  function newCreation() {
    setHistoryView('active')
    setSelected('')
    setGoal('')
    setReferenceId(null)
    setWorkflow(null)
    setError('')
    setNotice('')
  }
  async function action(fn: () => Promise<void>) {
    setBusy(true)
    setError('')
    try {
      await fn()
    } catch (e) {
      setError(workflowApi.errorMessage(e))
    } finally {
      setBusy(false)
    }
  }
  async function start() {
    if (readOnlyHistory) {
      setError('请先恢复此创作记录，再继续制作或修改。')
      return
    }
    await action(async () => {
      const report = await checkReadiness()
      if (!report.ready) {
        setError(
          '配置检查发现需要处理的项目，请按检查结果打开模型设置或模型连接。',
        )
        return
      }
      const s = await api.start({
        goal,
        config,
        referenceVersionId: reference || null,
        parentId: current?.id ?? null,
        scriptOnly: creationMode === 'script',
        mode: creationMode === 'series' ? 'series' : 'short',
      })
      setSessions((old) => [s, ...old.filter((item) => item.id !== s.id)])
      setSelected(s.id)
      setGoal('')
      setReferenceId(null)
      setNotice('')
    })
  }
  async function updateHistory(
    session: api.Session,
    operation: api.HistoryAction,
    title?: string,
  ) {
    setBusy(true)
    try {
      if (operation === 'purge') {
        await api.purgeHistory(session.id)
        setSessions((items) => items.filter((s) => s.id !== session.id))
        if (selected === session.id) {
          setSelected('')
          setReferenceId(null)
          setWorkflow(null)
        }
        setError('')
        setNotice('创作记录已彻底删除，无法恢复。关联项目与媒体文件保留。')
        return
      }
      const updated = await api.updateHistory(session.id, operation, title)
      setSessions((items) =>
        items.map((s) => (s.id === updated.id ? updated : s)),
      )
      if (selected === updated.id && api.historyView(updated) !== historyView) {
        setSelected('')
        setReferenceId(null)
        setWorkflow(null)
      }
      setError('')
      setNotice(
        operation === 'trash'
          ? '已移入最近删除，关联项目与素材保留。'
          : operation === 'archive'
            ? '已归档，可在“已归档”中查看或恢复。'
            : operation === 'restore'
              ? `已恢复到“${api.historyView(updated) === 'archived' ? '已归档' : '创作历史'}”。`
              : '创作历史已更新。',
      )
    } finally {
      setBusy(false)
    }
  }
  const videoUrl =
    videoPreview?.versionId === current?.videoVersionId ? videoPreview?.url : ''
  const currentWorkflow = workflow?.id === current?.workflowId ? workflow : null
  const story = currentWorkflow?.nodes.find((n) => n.kind === 'story')?.output
    ?.value
  const board = currentWorkflow?.nodes.find((n) => n.kind === 'storyboard')
    ?.output?.value
  const configuredText = providers.find((p) => p.id === config.providerId)
  return (
    <div className="agent-workspace">
      <CreationHistory
        sessions={sessions}
        selected={selected}
        view={historyView}
        disabled={busy || !isDesktop}
        onNew={newCreation}
        onView={(view) => {
          setHistoryView(view)
          setSelected('')
          setReferenceId(null)
          setError('')
          setNotice('')
        }}
        onSelect={(id) => {
          setSelected(id)
          setReferenceId(null)
          setError('')
          setNotice('')
        }}
        onUpdate={updateHistory}
        onBatch={async (ids, action) => {
          setBusy(true)
          try {
            const changed = new Set(await api.batchHistory(ids, action))
            setSessions((items) =>
              action === 'purge'
                ? items.filter((s) => !changed.has(s.id))
                : items.map((s) =>
                    changed.has(s.id)
                      ? {
                          ...s,
                          history: {
                            title: null,
                            pinned: false,
                            archivedAt: null,
                            ...s.history,
                            deletedAt: null,
                          },
                        }
                      : s,
                  ),
            )
            if (changed.has(selected)) {
              setSelected('')
              setReferenceId(null)
              setWorkflow(null)
            }
            setError('')
            setNotice(
              action === 'purge'
                ? `已彻底删除 ${changed.size} 条创作记录，关联项目与媒体保留。`
                : `已恢复 ${changed.size} 条创作记录到原分类。`,
            )
          } finally {
            setBusy(false)
          }
        }}
      />
      <section className="agent-main">
        <header className="agent-topline">
          <div>
            <span className="agent-wordmark">FRAME / DIRECTOR</span>
            <strong>灵感创作</strong>
          </div>
          <div className="agent-actions">
            <button
              className="small-button"
              disabled={!isDesktop || busy || loading}
              onClick={() =>
                void action(async () => {
                  await checkReadiness()
                })
              }
            >
              检查配置
            </button>
            <button
              className="small-button"
              onClick={() => setShowSettings(true)}
            >
              模型设置
            </button>
            <button
              className="small-button"
              onClick={() => setShowSkills(true)}
            >
              技能库
            </button>
            <button
              className="text-button"
              onClick={() => onCanvas(current?.workflowId)}
            >
              高级画布 ↗
            </button>
          </div>
        </header>
        <div className="agent-conversation" ref={conversation}>
          {!current ? (
            <div className="agent-welcome">
              <div className="agent-aperture" aria-hidden="true">
                ✦
              </div>
              <p className="agent-overline">让想象，成为下一帧</p>
              <h1>告诉我，你想讲一个怎样的故事？</h1>
              <p>
                默认先写整部剧本和每集剧本，再锁定主角、配角三视图。
                <br />
                每一步完成后由你决定继续，或修改已经完成的内容。
              </p>
              <div className="agent-examples">
                {[
                  '一个雨夜，少女邮差给屋顶的小猫送来一封发光的信，做成12秒治愈动漫。',
                  '创作一段小机器人第一次看见日出的温暖故事，先帮我写剧本和分镜。',
                ].map((text, i) => (
                  <button
                    key={text}
                    onClick={() => {
                      setGoal(text)
                      setCreationMode(i === 1 ? 'script' : 'short')
                    }}
                  >
                    {i === 0 ? '✧ 治愈动漫短片' : '✎ 先打磨一个故事'}
                    <span>{text}</span>
                  </button>
                ))}
              </div>
              <p className="agent-getting-started">
                第一次使用：① 配置文本和视频模型；② 选择示例或写一句故事；③
                开始制作。想先试写故事，可选“先写剧本与分镜”。
              </p>
            </div>
          ) : (
            <div className="agent-thread">
              <article className="agent-user-message">
                <p>{current.request.goal}</p>
                {current.request.referenceVersionId && (
                  <AssetImage
                    versionId={current.request.referenceVersionId}
                    alt="本次创作参考图"
                  />
                )}
              </article>
              {current.plan && (
                <article className="agent-plan">
                  <small>导演的制作计划</small>
                  <h2>{api.sessionTitle(current)}</h2>
                  <p>{current.plan.summary}</p>
                  <div className="agent-plan-facts">
                    <span>剧本 {current.plan.storyDuration} 秒</span>
                    <span>
                      {current.plan.steps.includes('generate_video')
                        ? '本次视频'
                        : '分镜段落'}{' '}
                      {current.plan.duration} 秒
                    </span>
                    <span>{current.plan.shotCount} 个分镜</span>
                    <span>
                      {current.plan.generationMode === 'frame'
                        ? '使用参考首帧'
                        : '连续文生视频'}
                    </span>
                  </div>
                  {current.plan.steps.includes('generate_video') &&
                    current.plan.storyDuration > current.plan.duration && (
                      <p className="agent-scope-note">
                        完整剧本 {current.plan.storyDuration}{' '}
                        秒，本次仅制作第一段 {current.plan.duration}{' '}
                        秒；长片尚需后续段落与衔接制作。
                      </p>
                    )}
                </article>
              )}
              {current.request.mode === 'series' && current.series && (
                <SeriesProgress session={current} />
              )}
              <details className="agent-progress" open={api.running(current)}>
                <summary>
                  <span
                    className={api.running(current) ? 'agent-live-dot' : ''}
                  />
                  {api.statusNames[current.status] ?? current.status} ·
                  查看工具调用
                </summary>
                <ol>
                  {current.events.map((event, i) => (
                    <li key={i} data-state={event.status}>
                      <span>
                        {event.status === 'succeeded'
                          ? '✓'
                          : event.status === 'running'
                            ? '◌'
                            : '·'}
                      </span>
                      <div>
                        <strong>
                          {api.toolNames[event.tool] ?? event.tool}
                        </strong>
                        <p>{event.message}</p>
                      </div>
                    </li>
                  ))}
                </ol>
              </details>
              {story && 'content' in story && (
                <details
                  className="agent-artifact"
                  open={
                    !current.plan?.steps.includes('generate_video') &&
                    current.status === 'succeeded'
                  }
                >
                  <summary>✎ 查看完整剧本 · {story.title}</summary>
                  <p>{story.logline}</p>
                  <div className="agent-script">{story.content}</div>
                </details>
              )}
              {board && 'shots' in board && (
                <details className="agent-artifact">
                  <summary>▤ 查看分镜 · {board.shots.length} 个镜头</summary>
                  {board.shots.map((shot, i) => (
                    <article className="agent-shot" key={shot.id}>
                      <small>
                        {String(i + 1).padStart(2, '0')} / {shot.duration}秒 ·{' '}
                        {shot.camera}
                      </small>
                      <h3>{shot.title}</h3>
                      <p>{shot.description}</p>
                      {shot.dialogue && (
                        <blockquote>{shot.dialogue}</blockquote>
                      )}
                    </article>
                  ))}
                </details>
              )}
              {videoUrl && (
                <article className="agent-video-result">
                  <div>
                    <span>▸</span>
                    <h2>
                      {current.status === 'succeeded'
                        ? '你的短片已就绪'
                        : '候选视频 · 需要审看'}
                    </h2>
                  </div>
                  <video
                    controls
                    playsInline
                    src={videoUrl}
                    aria-label="Agent 生成视频"
                  />
                  <p>
                    保留模型原始画面与声音；播放后可继续提出修改，或进入高级画布调整字幕和配音。
                  </p>
                  <div className="agent-actions">
                    <button
                      className="button primary"
                      disabled={busy}
                      onClick={() =>
                        void action(async () => {
                          const path = await media.chooseExportPath()
                          if (path) {
                            await media.saveVideoCopy(
                              current.videoVersionId!,
                              path,
                            )
                            setNotice(`已保存：${path}`)
                          }
                        })
                      }
                    >
                      另存 MP4
                    </button>
                    <button
                      className="small-button"
                      onClick={() => onCanvas(current.workflowId)}
                    >
                      编辑这个项目 ↗
                    </button>
                  </div>
                </article>
              )}
              {!api.running(current) && current.status !== 'succeeded' && (
                <article className="agent-attention">
                  <h3>这一步需要处理</h3>
                  <p>{current.message}</p>
                  <div className="agent-actions">
                    <button
                      className="small-button"
                      onClick={() => setShowSettings(true)}
                    >
                      检查模型配置
                    </button>
                    {current.videoJobId && (
                      <button
                        className="small-button"
                        disabled={busy || active || readOnlyHistory}
                        onClick={() =>
                          void action(async () => {
                            const s = await api.resume(current.id)
                            setSessions((items) =>
                              items.map((item) =>
                                item.id === s.id ? s : item,
                              ),
                            )
                          })
                        }
                      >
                        继续查询原视频任务
                      </button>
                    )}
                  </div>
                  <small>
                    已完成的剧本、分镜和素材保留。生成结果未知时，请核对服务记录后再决定是否重新制作。
                  </small>
                </article>
              )}
            </div>
          )}
        </div>
        <div className="agent-composer-wrap">
          {current?.request.mode === 'series' &&
            current.series &&
            !readOnlyHistory &&
            !api.running(current) && (
              <SeriesDecision
                session={current}
                busy={busy}
                onDecide={(decision, stage, note) =>
                  void action(async () => {
                    const s = await api.decide(current.id, decision, stage, note)
                    setSessions((items) =>
                      items.map((item) => (item.id === s.id ? s : item)),
                    )
                  })
                }
              />
            )}
          {readinessReport && (
            <details className="agent-readiness" open={!readinessReport.ready}>
              <summary>
                {readinessReport.ready
                  ? '本机配置检查通过 · 查看详情'
                  : '开始前还有配置需要处理'}
              </summary>
              <ul>
                {readinessReport.checks.map((check) => (
                  <li
                    key={check.label}
                    className={
                      check.status === 'error' ? 'agent-error' : undefined
                    }
                  >
                    <strong>
                      {check.status === 'error'
                        ? '需处理'
                        : check.status === 'warning'
                          ? '提示'
                          : '已检查'}{' '}
                      · {check.label}
                    </strong>
                    <span>{check.message}</span>
                  </li>
                ))}
              </ul>
              <button
                type="button"
                className="small-button"
                onClick={() => setShowSettings(true)}
              >
                打开模型设置
              </button>
              <button type="button" className="small-button" onClick={onModels}>
                打开模型连接
              </button>
            </details>
          )}
          {readOnlyHistory && (
            <p className="agent-notice" role="status">
              此记录位于“
              {api.historyView(current!) === 'deleted' ? '最近删除' : '已归档'}
              ”，当前仅供查看。请通过历史操作菜单恢复后再继续创作。
            </p>
          )}
          {error && (
            <p className="agent-error" role="alert">
              {error}
            </p>
          )}
          {notice && (
            <p className="agent-notice" role="status">
              {notice}
            </p>
          )}
          {!isDesktop && (
            <p className="agent-notice">
              当前为界面预览，请在桌面应用中自动调用模型。
            </p>
          )}
          {!configuredText && !loading && (
            <p className="agent-notice">
              先连接一个文本模型，就能让 Agent 理解和规划你的创作。
              <button className="text-button" onClick={onModels}>
                配置模型 ↗
              </button>
            </p>
          )}
          <form
            className="agent-composer"
            onSubmit={(e) => {
              e.preventDefault()
              void start()
            }}
          >
            {reference && (
              <div className="agent-reference">
                <AssetImage versionId={reference} alt="待使用的角色参考图" />
                <span>参考图将用于首帧图生模式</span>
                <button
                  type="button"
                  aria-label="移除创作参考图"
                  onClick={() => setReferenceId('')}
                >
                  ✕
                </button>
              </div>
            )}
            <textarea
              aria-label="告诉 Agent 你的创作需求"
              disabled={readOnlyHistory}
              placeholder={
                current
                  ? '继续告诉我你的修改要求，新版本会保留原作品…'
                  : '描述想要的动漫故事、人物与风格，Agent 会规划并调用创作工具…'
              }
              value={goal}
              maxLength={5000}
              rows={3}
              onChange={(e) => setGoal(e.target.value)}
              onKeyDown={(e) => {
                if (
                  (e.ctrlKey || e.metaKey) &&
                  e.key === 'Enter' &&
                  !busy &&
                  !active &&
                  isDesktop &&
                  goal.trim() &&
                  configuredText
                ) {
                  e.preventDefault()
                  void start()
                }
              }}
            />
            <div className="agent-composer-bar">
              <div className="agent-actions">
                <input
                  ref={fileInput}
                  type="file"
                  accept="image/png,image/jpeg,image/webp"
                  aria-label="上传 Agent 参考图"
                  hidden
                  onChange={(e) => {
                    const file = e.target.files?.[0]
                    if (file)
                      void action(async () =>
                        setReferenceId(
                          (await media.importImage(file)).versionId,
                        ),
                      )
                    e.target.value = ''
                  }}
                />
                <button
                  type="button"
                  className="agent-add"
                  title="添加参考图"
                  aria-label="添加创作参考图"
                  disabled={!isDesktop || busy || readOnlyHistory}
                  onClick={() => fileInput.current?.click()}
                >
                  ＋
                </button>
                <select
                  aria-label="Agent 创作模式"
                  value={creationMode}
                  disabled={readOnlyHistory}
                  onChange={(e) =>
                    setCreationMode(
                      e.target.value as 'series' | 'short' | 'script',
                    )
                  }
                >
                  <option value="series">六步确认 · 分集创作</option>
                  <option value="short">✦ 自动制作短片</option>
                  <option value="script">✎ 只写短片剧本</option>
                </select>
                <button
                  type="button"
                  className="text-button"
                  onClick={() => setShowSkills(true)}
                >
                  技能 · 自动
                </button>
              </div>
              <div className="agent-send">
                <small>{goal.length}/5000</small>
                {active ? (
                  <button
                    type="button"
                    className="small-button"
                    disabled={busy}
                    onClick={() =>
                      void action(() =>
                        api.stop(sessions.find(api.running)!.id),
                      )
                    }
                  >
                    停止自动制作
                  </button>
                ) : (
                  <button
                    className="button primary"
                    disabled={
                      !isDesktop ||
                      loading ||
                      busy ||
                      readOnlyHistory ||
                      !goal.trim() ||
                      !configuredText
                    }
                  >
                    {busy
                      ? '正在启动…'
                      : creationMode === 'script'
                        ? '开始创作剧本'
                        : creationMode === 'short'
                          ? '开始自动制作 ↑'
                          : '开始分集创作'}
                  </button>
                )}
              </div>
            </div>
          </form>
          <p className="agent-composer-caption">
            {configuredText
              ? `${configuredText.name} · ${configuredText.model}`
              : '配置一次模型，后续自动调用'}{' '}
            · 媒体预算预留上限 ${(config.budgetMicroUsd / 1000000).toFixed(2)} /
            次 · Ctrl / ⌘ + Enter 发送
          </p>
          {creationMode === 'series' && (
            <p className="agent-composer-caption">
              先根据需求写完整的整部剧本，再写每集详细剧本，然后只锁定这些剧本里实际出场的主角和配角三视图。每一步完成后，由你决定继续还是修改已完成内容。
            </p>
          )}
        </div>
      </section>
      {showSettings && (
        <AgentSettings
          config={config}
          providers={providers}
          onSave={setConfig}
          onClose={() => setShowSettings(false)}
          onModels={onModels}
        />
      )}
      {showSkills && <SkillsPanel onClose={() => setShowSkills(false)} />}
    </div>
  )
}

function SeriesProgress({ session }: { session: api.Session }) {
  const series = session.series
  if (!series) return null
  const bible = series.series
  const story = series.episodeCount
    ? `第 ${series.episodeIndex + 1} 集 / 共 ${series.episodeCount} 集，第 ${series.segment} 段`
    : '整部故事尚未分集'
  return (
    <article className="agent-series">
      <p>
        已完成：
        {series.completed.length
          ? series.completed.map(api.stageLabel).join('、')
          : '还没有完成的步骤'}
        。当前故事：{story}。
      </p>
      <ol className="agent-stages">
        {api.stages.map(([id, name], index) => {
          const done = series.completed.includes(id)
          const current = series.focus === id
          return (
            <li
              key={id}
              data-state={done ? 'done' : current ? 'current' : 'pending'}
            >
              <span>{index + 1}</span>
              {name}
            </li>
          )
        })}
      </ol>
      {bible?.content && (
        <details open={series.focus === 'series_script'}>
          <summary>整部剧本 · {bible.title}</summary>
          <p>{bible.logline}</p>
          <div className="agent-script">{bible.content}</div>
          {bible.episodes && (
            <ul>
              {bible.episodes.map((episode) => (
                <li key={episode.index}>
                  第 {episode.index} 集 {episode.title}：{episode.outline}
                </li>
              ))}
            </ul>
          )}
        </details>
      )}
      {series.episodes.length > 0 && (
        <details open={series.focus === 'episode_scripts'}>
          <summary>分集剧本 · {series.episodes.length} 集</summary>
          {series.episodes.map((episode) => (
            <article key={episode.index}>
              <h3>
                第 {episode.index} 集 {episode.title}
              </h3>
              <div className="agent-script">{episode.content}</div>
              {episode.characters && episode.characters.length > 0 && (
                <p>本集出场：{episode.characters.join('、')}</p>
              )}
            </article>
          ))}
        </details>
      )}
      {series.characters.length > 0 && (
        <div className="agent-cast">
          {series.characters.map((character) => (
            <article key={character.name}>
              <strong>
                {character.role} · {character.name}
                {character.locked ? ' · 已锁定' : ' · 未锁定'}
              </strong>
              <p>{character.appearance}</p>
              <p>
                {character.appearsIn && character.appearsIn.length > 0
                  ? `出场：${character.appearsIn.map((index) => `第 ${index} 集`).join('、')}`
                  : '出场集将在分集剧本完成后确定'}
              </p>
              {character.versionId && (
                <AssetImage
                  versionId={character.versionId}
                  alt={`${character.name}三视图`}
                />
              )}
            </article>
          ))}
        </div>
      )}
    </article>
  )
}

function SeriesDecision({
  session,
  busy,
  onDecide,
}: {
  session: api.Session
  busy: boolean
  onDecide: (
    action: 'continue' | 'next_segment' | 'revise' | 'finish_lock' | 'resume_media',
    stage?: string,
    note?: string,
  ) => void
}) {
  const series = session.series
  const [stage, setStage] = useState(series?.focus ?? 'series_script')
  const [note, setNote] = useState('')
  if (!series) return null
  const waiting = session.status === 'awaiting'
  const doneVideo = series.focus === 'video' && series.completed.includes('video')
  const hasNextEpisode = series.episodeIndex + 1 < series.episodeCount
  const pendingMedia =
    (!!session.videoJobId && !session.videoVersionId) ||
    !!series.keyframeJobId ||
    series.characters.some((character) => character.imageJobId && !character.locked)
  const canFinishLock =
    series.focus === 'character_lock' &&
    series.characters.some((character) => !character.locked) &&
    !series.characters.some((character) => character.imageJobId && !character.locked)
  const choices = series.completed.length
    ? series.completed
    : [series.focus]
  return (
    <section className="agent-gate" aria-label="制作确认">
      <strong>
        {waiting
          ? `${api.stageLabel(series.focus)}已完成`
          : session.message || '这一步需要你处理'}
      </strong>
      <p>
        {waiting
          ? `已完成：${
              series.completed.map(api.stageLabel).join('、') || '当前步骤'
            }。当前故事：第 ${series.episodeIndex + 1} 集 / 共 ${
              series.episodeCount || '—'
            } 集。请决定继续下一步，或修改已经完成的内容。未确认前不会提交后续生成。`
          : '失败或结果未知时不会自动重做。有任务号的图片或视频请先查询原任务。'}
      </p>
      <div className="agent-actions">
        {waiting &&
          (doneVideo
            ? hasNextEpisode
            : api.stages.some(([id], index) => id === series.focus && index < 5)) && (
          <button
            type="button"
            className="button primary"
            disabled={busy}
            onClick={() => onDecide('continue')}
          >
            {doneVideo
              ? `继续第 ${series.episodeIndex + 2} 集分镜`
              : `继续：${api.stageLabel(api.stages[api.stages.findIndex(([id]) => id === series.focus) + 1][0])}`}
          </button>
        )}
        {waiting && doneVideo && !series.coversEnding && (
          <button
            type="button"
            className="small-button"
            disabled={busy}
            onClick={() => onDecide('next_segment')}
          >
            继续本集下一段
          </button>
        )}
        {pendingMedia && (
          <button
            type="button"
            className="small-button"
            disabled={busy}
            onClick={() => onDecide('resume_media')}
          >
            查询已提交任务
          </button>
        )}
        {canFinishLock && (
          <button
            type="button"
            className="small-button"
            disabled={busy}
            onClick={() => onDecide('finish_lock')}
          >
            继续锁定未提交的角色
          </button>
        )}
      </div>
      <label>
        修改已完成内容
        <select
          aria-label="要修改的步骤"
          value={stage}
          onChange={(e) => setStage(e.target.value)}
        >
          {choices.map((id) => (
            <option key={id} value={id}>
              {api.stageLabel(id)}
            </option>
          ))}
        </select>
      </label>
      <textarea
        aria-label="修改说明"
        value={note}
        maxLength={2000}
        rows={2}
        placeholder="说明要改哪一段、哪个角色或哪一集。未提到的设定会保留。"
        onChange={(e) => setNote(e.target.value)}
      />
      <button
        type="button"
        className="small-button"
        disabled={busy || !note.trim()}
        onClick={() => onDecide('revise', stage, note.trim())}
      >
        按说明重新生成这一步
      </button>
    </section>
  )
}

