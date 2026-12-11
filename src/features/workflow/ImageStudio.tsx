import { useEffect, useRef, useState, type ReactNode } from 'react'
import { isDesktop } from '@/shared/lib/desktop'
import { errorMessage } from './api'
import * as api from './mediaApi'
import type { Shot, Workflow } from './model'
import type { useMedia } from './useMedia'
import { AssetImage } from './AssetImage'
import { CloudImageForm } from './CloudImageForm'
import { CloudImageRecovery } from './CloudImageRecovery'
import { ComfyModelManager } from './ComfyModelManager'
import { BatchSubmit, ImageBatchHistory, type BatchTarget } from './ImageBatch'
import './media.css'
import { productionPrompt } from './production'

export interface ShotTarget {
  nodeId: string
  shotId: string
}
interface Props {
  workflow: Workflow
  target: ShotTarget | null
  onTarget: (target: ShotTarget) => void
  media: ReturnType<typeof useMedia>
  busy: boolean
  save: (workflow: Workflow) => Promise<void>
  onFrameSelected: (context: api.ShotContext, versionId: string) => void
}
const jobLabels: Record<string, string> = {
  submitting: '提交中',
  saving: '保存中',
  waiting: '生成中',
  downloading: '保存中',
  succeeded: '已完成',
  paused: '待继续查询',
  unknown: '提交结果未知',
  failed: '失败',
}
const versionLabel = (id: string) => `${id.slice(0, 8)}…${id.slice(-2)}`

export function ImageStudio({
  workflow,
  target,
  onTarget,
  media,
  busy,
  save,
  onFrameSelected,
}: Props) {
  const shots = workflow.nodes.flatMap((n) =>
    n.kind === 'storyboard' && n.output && 'shots' in n.output.value
      ? n.output.value.shots.map((shot) => ({
          shot,
          node: n,
          artifactId: n.output!.id,
        }))
      : [],
  )
  const selected =
    shots.find(
      (s) => s.node.id === target?.nodeId && s.shot.id === target.shotId,
    ) ?? shots[0]
  const context: api.ShotContext | null = selected
    ? {
        workflowId: workflow.id,
        nodeId: selected.node.id,
        artifactId: selected.artifactId,
        shotId: selected.shot.id,
      }
    : null
  const frame = media.frames.find((f) => api.sameShot(f.context, context))
  const [pending, setPending] = useState<{
    asset: api.ImageAsset
    context: api.ShotContext
  } | null>(null)
  const [working, setWorking] = useState(false)
  const [filter, setFilter] = useState<'shot' | 'all'>('shot')
  const [generator, setGenerator] = useState<'cloud' | 'local'>('cloud')
  const [limit, setLimit] = useState(40)
  const [roleName, setRoleName] = useState('')
  const [batchRevision, setBatchRevision] = useState(0)
  const batchTargets = shots
    .filter((item) => !item.node.stale)
    .map((item) => ({
      context: {
        workflowId: workflow.id,
        nodeId: item.node.id,
        artifactId: item.artifactId,
        shotId: item.shot.id,
      },
      prompt: productionPrompt(workflow, item.shot.imagePrompt),
      label: `${item.shot.id} · ${item.shot.title}`,
    }))
  const startBatch = (requests: api.BatchRequest[]) =>
    action(async () => {
      await save(workflow)
      await api.startImageBatch(requests)
      setBatchRevision((value) => value + 1)
    })
  const fileInput = useRef<HTMLInputElement>(null)
  const library =
    filter === 'all'
      ? media.assets
      : media.assets.filter(
          (a) =>
            api.sameShot(a.context, context) ||
            a.versionId === frame?.versionId,
        )
  async function action(fn: () => Promise<unknown>) {
    setWorking(true)
    media.setError('')
    try {
      await fn()
      await media.refresh()
    } catch (e) {
      media.setError(errorMessage(e))
    } finally {
      setWorking(false)
    }
  }
  const canSelect =
    isDesktop && !busy && !working && !!selected && !selected.node.stale
  function propose(asset: api.ImageAsset) {
    if (canSelect && context) setPending({ asset, context })
  }
  return (
    <div className="image-studio">
      <div className="image-studio-top">
        <div>
          <p className="eyebrow">FRAME LAB / 镜头首帧</p>
          <h2>让分镜成为画面</h2>
          <p className="field-hint">
            生成候选、比较版本，选定一张再进入下一步。
          </p>
        </div>
        <button
          className="small-button"
          disabled={!isDesktop || working}
          onClick={() => fileInput.current?.click()}
        >
          ＋ 导入图片
        </button>
        <input
          ref={fileInput}
          aria-label="导入本地图片"
          type="file"
          accept="image/png,image/jpeg,image/webp"
          hidden
          onChange={(e) => {
            const file = e.target.files?.[0]
            e.target.value = ''
            if (file) {
              setFilter('all')
              void action(() => api.importImage(file))
            }
          }}
        />
      </div>
      {!isDesktop && (
        <p className="preview-strip">
          浏览器可预览首帧制作界面；云端或本机生图、保存图片请使用桌面应用。
        </p>
      )}
      {media.error && (
        <div className="workflow-error" role="alert">
          {media.error}
          <button className="text-button" onClick={() => media.setError('')}>
            关闭
          </button>
        </div>
      )}
      <div className="image-studio-layout">
        <aside className="image-settings">
          <label className="field-label">
            目标镜头
            <select
              aria-label="首帧目标镜头"
              value={selected ? `${selected.node.id}/${selected.shot.id}` : ''}
              onChange={(e) => {
                const shot = shots.find(
                  (s) => `${s.node.id}/${s.shot.id}` === e.target.value,
                )
                if (shot)
                  onTarget({ nodeId: shot.node.id, shotId: shot.shot.id })
              }}
            >
              {!shots.length && <option value="">请先生成或录入分镜</option>}
              {shots.map((s) => (
                <option
                  key={`${s.node.id}/${s.shot.id}`}
                  value={`${s.node.id}/${s.shot.id}`}
                >
                  {s.node.label} · {s.shot.id} {s.shot.title}
                </option>
              ))}
            </select>
          </label>
          {selected && context ? (
            <>
              <div
                className="image-generator-switch"
                role="group"
                aria-label="生图方式"
              >
                <button
                  type="button"
                  className={`small-button ${generator === 'cloud' ? 'selected' : ''}`}
                  aria-pressed={generator === 'cloud'}
                  onClick={() => setGenerator('cloud')}
                >
                  云端生图
                </button>
                <button
                  type="button"
                  className={`small-button ${generator === 'local' ? 'selected' : ''}`}
                  aria-pressed={generator === 'local'}
                  onClick={() => setGenerator('local')}
                >
                  本机 ComfyUI
                </button>
              </div>
              {generator === 'cloud' ? (
                <CloudImageForm
                  batchTargets={batchTargets}
                  onBatch={startBatch}
                  key={`${workflow.id}/${context.artifactId}/${context.shotId}/${JSON.stringify(workflow.production)}`}
                  context={context}
                  shot={{
                    ...selected.shot,
                    imagePrompt: productionPrompt(
                      workflow,
                      selected.shot.imagePrompt,
                    ),
                  }}
                  disabled={
                    busy || working || media.running || selected.node.stale
                  }
                  onStart={(request) =>
                    action(async () => {
                      await save(workflow)
                      await api.startCloudImageJob(request)
                    })
                  }
                  onError={media.setError}
                  roleReferences={media.roleReferences}
                  assets={media.assets}
                />
              ) : (
                <ImageForm
                  batchTargets={batchTargets}
                  onBatch={startBatch}
                  key={`${workflow.id}/${context.artifactId}/${context.shotId}/${JSON.stringify(workflow.production)}`}
                  context={context}
                  shot={{
                    ...selected.shot,
                    imagePrompt: productionPrompt(
                      workflow,
                      selected.shot.imagePrompt,
                    ),
                  }}
                  disabled={
                    busy || working || media.running || selected.node.stale
                  }
                  onStart={(request) =>
                    action(async () => {
                      await save(workflow)
                      await api.startImageJob(request)
                    })
                  }
                  onError={media.setError}
                  roleReferences={media.roleReferences}
                  assets={media.assets}
                />
              )}
            </>
          ) : (
            <div className="media-empty">
              分镜就绪后，这里会自动带入镜头的生图提示词。也可以先导入图片到本地素材库。
            </div>
          )}
          {selected?.node.stale && (
            <p role="alert" className="workflow-error">
              上游内容已变化，请重新生成或确认分镜后再绑定首帧。
            </p>
          )}
        </aside>
        <div className="image-results">
          <section className="role-reference-panel" aria-label="角色参考图">
            <h3>角色参考图</h3>
            <p className="field-hint">
              给角色命名，再从下方素材中绑定一个固定版本。文生图候选和导入图片都可作为参考图。
            </p>
            <label className="field-label">
              角色名称
              <input
                aria-label="角色名称"
                maxLength={80}
                value={roleName}
                onChange={(e) => setRoleName(e.target.value)}
                placeholder="例如：主角小猫"
              />
            </label>
            <div className="role-reference-list">
              {media.roleReferences.map((reference) => {
                const asset = media.assets.find(
                  (item) => item.versionId === reference.versionId,
                )
                return (
                  <div key={reference.roleName} className="role-reference-item">
                    <AssetImage
                      versionId={reference.versionId}
                      alt={reference.roleName}
                    />
                    <div>
                      <strong>{reference.roleName}</strong>
                      <small>
                        版本 {versionLabel(reference.versionId)} ·{' '}
                        {asset?.name ?? '素材不可用'}
                      </small>
                    </div>
                    <button
                      className="small-button"
                      onClick={() => setRoleName(reference.roleName)}
                    >
                      更新
                    </button>
                  </div>
                )
              })}
              {!media.roleReferences.length && <small>尚无角色参考图</small>}
            </div>
          </section>
          <div
            className="first-frame-target"
            onDragOver={(e) => {
              e.preventDefault()
              e.dataTransfer.dropEffect = canSelect ? 'copy' : 'none'
            }}
            onDrop={(e) => {
              e.preventDefault()
              const a = media.assets.find(
                (a) =>
                  a.versionId ===
                  e.dataTransfer.getData('application/frame-asset'),
              )
              if (a) propose(a)
            }}
          >
            {frame ? (
              <AssetImage versionId={frame.versionId} alt="已选镜头首帧" />
            ) : (
              <span className="first-frame-symbol">▧</span>
            )}
            <div>
              <strong>{frame ? '已选定镜头首帧' : '等待选择首帧'}</strong>
              <p>
                {frame
                  ? `版本 ${versionLabel(frame.versionId)} · 重新生成不会覆盖此选择`
                  : '点击候选图的选择按钮，或将素材拖到这里。'}
              </p>
              {selected?.node.stale && (
                <small>当前分镜已过期，此首帧仅作历史参考。</small>
              )}
            </div>
          </div>
          <div className="media-library-toolbar">
            <div>
              <button
                className={`small-button ${filter === 'shot' ? 'selected' : ''}`}
                onClick={() => setFilter('shot')}
              >
                当前镜头
              </button>
              <button
                className={`small-button ${filter === 'all' ? 'selected' : ''}`}
                onClick={() => setFilter('all')}
              >
                本地素材库
              </button>
            </div>
            <small>
              {library.length} 张{filter === 'all' ? ' · 最近 500 个版本' : ''}
            </small>
          </div>
          <div className="asset-grid">
            {library.slice(0, limit).map((a) => (
              <article
                className={`asset-card ${a.versionId === frame?.versionId ? 'is-selected' : ''}`}
                key={a.versionId}
                draggable={canSelect}
                onDragStart={(e) => {
                  e.dataTransfer.setData('application/frame-asset', a.versionId)
                  e.dataTransfer.effectAllowed = 'copy'
                }}
              >
                <AssetImage versionId={a.versionId} alt={a.name} />
                <div className="asset-card-info">
                  <strong title={a.name}>{a.name}</strong>
                  <small>
                    {a.width} × {a.height} ·{' '}
                    {a.source === 'import'
                      ? '导入'
                      : a.source === 'openai'
                        ? 'OpenAI'
                        : 'ComfyUI'}
                  </small>
                  <small>
                    版本 {versionLabel(a.versionId)} ·{' '}
                    {new Date(a.createdAt).toLocaleTimeString('zh-CN')}
                  </small>
                  <button
                    className="small-button"
                    disabled={!canSelect || a.versionId === frame?.versionId}
                    onClick={() => propose(a)}
                  >
                    {a.versionId === frame?.versionId
                      ? '✓ 当前首帧'
                      : '选为首帧'}
                  </button>
                  <button
                    className="small-button"
                    disabled={!isDesktop || working || !roleName.trim()}
                    onClick={() =>
                      void action(async () => {
                        await save(workflow)
                        await api.setRoleReference(
                          workflow.id,
                          roleName,
                          a.versionId,
                        )
                      })
                    }
                  >
                    绑定为角色参考图
                  </button>
                </div>
              </article>
            ))}
          </div>
          {!library.length && (
            <div className="media-empty">
              <span>▧</span>
              <strong>
                {filter === 'shot'
                  ? '这个镜头还没有候选图'
                  : '你的本地图片素材库'}
              </strong>
              <p>
                {filter === 'shot'
                  ? '使用云端或本机模型生成图片，或切换到素材库选用已有画面。'
                  : '导入 PNG、JPEG、WebP，原图和缩略图会保存到本机。'}
              </p>
            </div>
          )}
          {library.length > limit && (
            <button
              className="small-button"
              onClick={() => setLimit((n) => n + 40)}
            >
              显示更多版本
            </button>
          )}
          <details className="image-job-history" open>
            <summary>云端图片任务记录 · {media.cloudJobs.length}</summary>
            {!media.cloudJobs.length && (
              <p className="field-hint">
                云端请求的模型、状态与候选版本会保存在这里。
              </p>
            )}
            {media.cloudJobs.map((job) => (
              <article key={job.id}>
                <div className="image-job-title">
                  <strong>{job.request.context.shotId}</strong>
                  <span
                    className={`badge ${job.status === 'failed' || job.status === 'unknown' ? 'danger' : ''}`}
                  >
                    {jobLabels[job.status] ?? job.status}
                  </span>
                  <time>{new Date(job.createdAt).toLocaleString('zh-CN')}</time>
                </div>
                <p>{job.message}</p>
                {job.estimatedCostMicroUsd > 0 && (
                  <small>
                    本地预算预留：{api.formatUsd(job.estimatedCostMicroUsd)}
                  </small>
                )}
                <details>
                  <summary>生成参数</summary>
                  <p>
                    模型：{job.request.model} · {job.request.size} ·{' '}
                    {job.request.quality}
                  </p>
                  <p>提示词：{job.request.positive}</p>
                  <p>
                    方式：
                    {job.request.referenceVersionId
                      ? `图生图 · 参考版本 ${versionLabel(job.request.referenceVersionId)}`
                      : '文生图'}
                  </p>
                  <p>避免元素：{job.request.negative || '无'}</p>
                </details>
                {job.status === 'unknown' && (
                  <CloudImageRecovery
                    job={job}
                    disabled={!isDesktop || busy || working || media.running}
                    onRecover={(url) =>
                      action(() => api.recoverCloudImageJob(job.id, url))
                    }
                  />
                )}
              </article>
            ))}
          </details>
          <details className="image-job-history" open>
            <summary>ComfyUI 图片任务记录 · {media.jobs.length}</summary>
            {!media.jobs.length && (
              <p className="field-hint">
                这里会保留生成参数、任务 ID 和候选版本。
              </p>
            )}
            {media.jobs.map((job) => (
              <article key={job.id}>
                <div className="image-job-title">
                  <strong>{job.request.context.shotId}</strong>
                  <span
                    className={`badge ${job.status === 'failed' || job.status === 'unknown' ? 'danger' : ''}`}
                  >
                    {jobLabels[job.status] ?? job.status}
                  </span>
                  <time>{new Date(job.createdAt).toLocaleString('zh-CN')}</time>
                </div>
                <p>{job.message}</p>
                <details>
                  <summary>生成参数</summary>
                  <p>
                    {job.request.workflowJson
                      ? `自定义工作流 · SaveImage #${job.request.outputNodeId}`
                      : job.request.preset === 'flux1-dev-fp8'
                        ? `FLUX.1-dev FP8 · ${job.request.checkpoint}`
                        : `模型：${job.request.checkpoint}`}{' '}
                    · {job.request.width} × {job.request.height} ·{' '}
                    {job.request.count} 张 · Seed {job.request.seed} ·{' '}
                    {job.request.steps} 步
                  </p>
                  <p>
                    方式：
                    {job.request.referenceVersionId
                      ? job.request.workflowJson
                        ? '自定义工作流 · 含参考图'
                        : '图生图重绘'
                      : job.request.workflowJson
                        ? '自定义工作流'
                        : '文生图'}
                  </p>
                  {job.request.referenceVersionId && (
                    <p>
                      参考图版本：{versionLabel(job.request.referenceVersionId)}
                    </p>
                  )}
                  {((!job.request.workflowJson &&
                    !!job.request.referenceVersionId) ||
                    job.request.workflowJson?.includes('{{denoise}}')) && (
                    <p>重绘幅度：{(job.request.denoise ?? 1).toFixed(2)}</p>
                  )}
                  <p>正面：{job.request.positive}</p>
                  <p>负面：{job.request.negative || '无'}</p>
                  <p>任务 ID：{job.promptId ?? '尚未收到'}</p>
                </details>
                {job.status === 'paused' && (
                  <button
                    className="small-button"
                    disabled={working || media.running}
                    onClick={() =>
                      void action(() => api.resumeImageJob(job.id))
                    }
                  >
                    继续查询原任务
                  </button>
                )}
                {api.isImageRunning(job) && (
                  <button
                    className="small-button"
                    disabled={working}
                    onClick={() => void action(() => api.pauseImageJob(job.id))}
                  >
                    停止等待
                  </button>
                )}
              </article>
            ))}
          </details>
        </div>
      </div>
      <ImageBatchHistory
        workflowId={workflow.id}
        revision={batchRevision}
        onError={media.setError}
        onRefresh={media.refresh}
      />
      {pending && (
        <SelectionDialog onClose={() => setPending(null)}>
          <h3 id="frame-selection-title">确认镜头首帧</h3>
          <AssetImage
            versionId={pending.asset.versionId}
            alt={pending.asset.name}
          />
          <p>
            将「{pending.asset.name}」绑定到镜头 {pending.context.shotId}
            。之前的素材版本会继续保留。
          </p>
          <div className="form-actions">
            <button
              className="button secondary"
              autoFocus
              disabled={working}
              onClick={() => setPending(null)}
            >
              返回
            </button>
            <button
              className="button primary"
              disabled={
                working ||
                busy ||
                !api.sameShot(pending.context, context) ||
                !!selected?.node.stale
              }
              onClick={() =>
                void action(async () => {
                  await save(workflow)
                  await api.selectFirstFrame(
                    pending.context,
                    pending.asset.versionId,
                  )
                  onFrameSelected(pending.context, pending.asset.versionId)
                  setPending(null)
                })
              }
            >
              确认使用此版本
            </button>
          </div>
        </SelectionDialog>
      )}
    </div>
  )
}

function SelectionDialog({
  children,
  onClose,
}: {
  children: ReactNode
  onClose: () => void
}) {
  const ref = useRef<HTMLDialogElement>(null)
  useEffect(() => {
    const dialog = ref.current
    dialog?.showModal()
    return () => dialog?.close()
  }, [])
  return (
    <dialog
      ref={ref}
      className="frame-selection-dialog"
      aria-labelledby="frame-selection-title"
      onCancel={(e) => {
        e.preventDefault()
        onClose()
      }}
    >
      {children}
    </dialog>
  )
}

function ImageForm({
  context,
  shot,
  disabled,
  onStart,
  onError,
  roleReferences,
  assets,
  batchTargets,
  onBatch,
}: {
  context: api.ShotContext
  shot: Shot
  disabled: boolean
  onStart: (request: api.ImageRequest) => Promise<void>
  onError: (message: string) => void
  roleReferences: api.RoleReference[]
  assets: api.ImageAsset[]
  batchTargets: BatchTarget[]
  onBatch: (requests: api.BatchRequest[]) => Promise<void>
}) {
  const [request, setRequest] = useState<api.ImageRequest>(() => ({
    context,
    baseUrl: 'http://127.0.0.1:8188',
    checkpoint: '',
    positive: shot.imagePrompt,
    negative: 'blurry, low quality, watermark, text',
    width: 512,
    height: 768,
    steps: 20,
    seed: Math.floor(Math.random() * 1_000_000_000),
    count: 1,
    workflowJson: '',
    outputNodeId: '',
    referenceVersionId: null,
    denoise: 0.65,
  }))
  const [mode, setMode] = useState<'standard' | 'flux' | 'custom'>('standard')
  const [checkpoints, setCheckpoints] = useState<string[]>([])
  const [connection, setConnection] = useState('尚未检测连接')
  const [testing, setTesting] = useState(false)
  const [loaded, setLoaded] = useState(false)
  useEffect(() => {
    let alive = true
    api
      .imageSettings()
      .then((saved) => {
        if (alive && saved) {
          setRequest((r) => ({
            ...r,
            baseUrl: saved.baseUrl,
            checkpoint: saved.checkpoint,
            width: saved.width,
            height: saved.height,
            steps: saved.steps,
            count: saved.count,
            negative: saved.negative,
            workflowJson: saved.workflowJson ?? '',
            outputNodeId: saved.outputNodeId ?? '',
            referenceVersionId: null,
            denoise: saved.denoise ?? 0.65,
          }))
          setMode(
            saved.workflowJson
              ? 'custom'
              : saved.preset === 'flux1-dev-fp8'
                ? 'flux'
                : 'standard',
          )
        }
      })
      .catch((e) => {
        if (alive) onError(errorMessage(e))
      })
      .finally(() => {
        if (alive) setLoaded(true)
      })
    return () => {
      alive = false
    }
  }, [onError])
  function field<K extends keyof api.ImageRequest>(
    key: K,
    value: api.ImageRequest[K],
  ) {
    setRequest((r) => ({ ...r, [key]: value }))
  }
  async function test() {
    setTesting(true)
    setConnection('正在检测…')
    try {
      const names = await api.testComfy(request.baseUrl)
      setCheckpoints(names)
      setConnection(
        mode === 'flux' && !names.includes('flux1-dev-fp8.safetensors')
          ? '服务已连接，但未识别 FLUX.1-dev FP8；请检查模型目录并重启 ComfyUI'
          : names.length
            ? `连接成功 · ${names.length} 个模型`
            : '服务已连接，但没有找到 Checkpoint 模型',
      )
      if (mode === 'standard' && !names.includes(request.checkpoint))
        field('checkpoint', names[0] ?? '')
    } catch (e) {
      setCheckpoints([])
      setConnection(errorMessage(e))
    } finally {
      setTesting(false)
    }
  }
  async function loadWorkflow(file: File | undefined) {
    if (!file) return
    if (file.size > 256_000) {
      onError('工作流 JSON 不能超过 256 KB')
      return
    }
    const json = await file.text()
    try {
      const parsed: unknown = JSON.parse(json)
      if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed))
        throw new Error('请导入 ComfyUI 导出的 API 格式 JSON')
      const outputs = Object.entries(parsed).filter(
        ([, node]) =>
          !!node &&
          typeof node === 'object' &&
          'class_type' in node &&
          node.class_type === 'SaveImage',
      )
      const firstOutput = outputs[0]
      if (!firstOutput) throw new Error('工作流中需要 SaveImage 输出节点')
      setRequest((r) => ({
        ...r,
        workflowJson: json,
        outputNodeId: firstOutput[0],
      }))
      setMode('custom')
    } catch (error) {
      onError(errorMessage(error))
    }
  }
  const roleVersionIds = new Set(roleReferences.map((role) => role.versionId))
  const referenceOptions = (
    <>
      {!!roleReferences.length && (
        <optgroup label="角色参考图">
          {roleReferences.map((role) => (
            <option key={role.roleName} value={role.versionId}>
              {role.roleName} ·{' '}
              {assets.find((asset) => asset.versionId === role.versionId)
                ?.name ?? role.versionId}
            </option>
          ))}
        </optgroup>
      )}
      <optgroup label="本地素材版本">
        {assets
          .filter((asset) => !roleVersionIds.has(asset.versionId))
          .map((asset) => (
            <option key={asset.versionId} value={asset.versionId}>
              {asset.name} · {versionLabel(asset.versionId)}
            </option>
          ))}
      </optgroup>
    </>
  )
  const showDenoise =
    (mode === 'standard' && !!request.referenceVersionId) ||
    (mode === 'custom' && !!request.workflowJson?.includes('{{denoise}}'))
  const submission: api.ImageRequest = {
    ...request,
    checkpoint:
      mode === 'flux' ? 'flux1-dev-fp8.safetensors' : request.checkpoint,
    negative: mode === 'flux' ? '' : request.negative,
    preset: mode === 'flux' ? 'flux1-dev-fp8' : 'sd',
    workflowJson: mode === 'custom' ? request.workflowJson : '',
    outputNodeId: mode === 'custom' ? request.outputNodeId : '',
    referenceVersionId: mode === 'flux' ? null : request.referenceVersionId,
  }
  return (
    <form
      className="image-form"
      onSubmit={(e) => {
        e.preventDefault()
        void (async () => {
          if (mode === 'flux') {
            const names = await api.testComfy(request.baseUrl)
            if (!names.includes('flux1-dev-fp8.safetensors'))
              throw new Error(
                'ComfyUI 未识别 flux1-dev-fp8.safetensors；请检查 models/checkpoints 路径并重启 ComfyUI',
              )
          }
          await onStart(submission)
        })().catch((error: unknown) => onError(errorMessage(error)))
      }}
    >
      <fieldset disabled={!loaded || disabled || testing || !isDesktop}>
        <label className="field-label">
          ComfyUI 地址
          <input
            aria-label="ComfyUI 地址"
            type="url"
            required
            value={request.baseUrl}
            onChange={(e) => {
              field('baseUrl', e.target.value)
              setCheckpoints([])
              setConnection('地址已修改，请重新检测')
            }}
          />
        </label>
        <button
          type="button"
          className="small-button"
          onClick={() => void test()}
        >
          检测连接与模型
        </button>
        <p className="field-hint" role="status">
          {connection}
        </p>
      </fieldset>
      <ComfyModelManager />
      <fieldset disabled={!loaded || disabled || testing || !isDesktop}>
        <label className="field-label">
          ComfyUI 工作流模式
          <select
            aria-label="ComfyUI 工作流模式"
            value={mode}
            onChange={(e) => {
              const next = e.target.value as 'standard' | 'flux' | 'custom'
              setMode(next)
              if (next === 'flux')
                setRequest((current) => ({
                  ...current,
                  width: 1024,
                  height: 1024,
                  steps: 20,
                  count: 1,
                }))
            }}
          >
            <option value="standard">Stable Diffusion（本机 ComfyUI）</option>
            <option value="flux">内置 FLUX.1-dev FP8 文生图</option>
            <option value="custom">导入 API 格式工作流</option>
          </select>
        </label>
        {mode !== 'custom' ? (
          <>
            <label className="field-label">
              标准 Stable Diffusion checkpoint（例如兼容 SD v1.x、SD 1.5 或 SDXL
              的模型文件）。将文件放进 ComfyUI 的 models/checkpoints
              文件夹并重启服务后，在此检测选择。
              <input
                list="comfy-checkpoints"
                aria-label="Checkpoint 模型"
                required
                maxLength={500}
                placeholder="选择或输入本机模型文件名"
                value={
                  mode === 'flux'
                    ? 'flux1-dev-fp8.safetensors'
                    : request.checkpoint
                }
                readOnly={mode === 'flux'}
                onChange={(e) => field('checkpoint', e.target.value)}
              />
              <datalist id="comfy-checkpoints">
                {checkpoints.map((name) => (
                  <option key={name} value={name} />
                ))}
              </datalist>
            </label>
            <p className="field-hint">
              {mode === 'flux'
                ? 'FLUX.1-dev FP8 单文件预设：CFG 1、Euler / simple，使用 FLUX 专用 latent 与 guidance；负面提示词不参与此预设。需遵守模型的非商业许可，显存和出图效果请在本机验证。'
                : '本机 Stable Diffusion 标准 checkpoint 流程；可加载兼容的 SD v1.x、SD 1.5 或 SDXL 模型文件。模型由本机 ComfyUI 执行，不经过视频中转站。'}
            </p>
            {mode === 'standard' && (
              <>
                <label className="field-label">
                  参考图（可选）
                  <select
                    aria-label="本机图生图参考图"
                    value={request.referenceVersionId ?? ''}
                    onChange={(e) =>
                      field('referenceVersionId', e.target.value || null)
                    }
                  >
                    <option value="">文生图（不使用参考图）</option>
                    {referenceOptions}
                  </select>
                </label>
                <p className="field-hint">
                  可选择角色图或任意本地素材版本。参考图按目标尺寸缩放，比例不同时会拉伸；这是参考图重绘，不保证人物身份一致。
                </p>
              </>
            )}
          </>
        ) : (
          <>
            <label className="field-label">
              导入 ComfyUI API 工作流 JSON
              <input
                aria-label="导入 ComfyUI API 工作流 JSON"
                type="file"
                accept=".json,application/json"
                onChange={(e) => void loadWorkflow(e.target.files?.[0])}
              />
            </label>
            <label className="field-label">
              工作流 JSON
              <textarea
                aria-label="ComfyUI API 工作流 JSON"
                required
                maxLength={256000}
                rows={6}
                value={request.workflowJson ?? ''}
                onChange={(e) => field('workflowJson', e.target.value)}
              />
            </label>
            <label className="field-label">
              SaveImage 输出节点 ID
              <input
                aria-label="SaveImage 输出节点 ID"
                required
                value={request.outputNodeId ?? ''}
                onChange={(e) => field('outputNodeId', e.target.value)}
              />
            </label>
            <label className="field-label">
              参考图（角色或本地素材，可选）
              <select
                aria-label="ComfyUI 角色参考图"
                value={request.referenceVersionId ?? ''}
                onChange={(e) =>
                  field('referenceVersionId', e.target.value || null)
                }
              >
                <option value="">不使用参考图</option>
                {referenceOptions}
              </select>
            </label>
            <p className="field-hint">
              从 ComfyUI 导出 API 格式，在对应输入值中使用 {'{{positive}}'}、
              {'{{negative}}'}、{'{{seed}}'}、{'{{width}}'}、{'{{height}}'}、
              {'{{steps}}'}、{'{{count}}'}、{'{{checkpoint}}'}、{'{{denoise}}'}
              ；图生图请在 LoadImage.image 中使用 {'{{reference_image}}'}{' '}
              并选择参考图。输出前缀可用 {'{{output_prefix}}'}。
            </p>
          </>
        )}
        {showDenoise && (
          <label className="field-label">
            重绘幅度：{(request.denoise ?? 0.65).toFixed(2)}
            <input
              aria-label="图生图重绘幅度"
              type="range"
              min={0.05}
              max={1}
              step={0.05}
              value={request.denoise ?? 0.65}
              onChange={(e) => field('denoise', Number(e.target.value))}
            />
            <span className="field-hint">
              数值越低越保留参考图，数值越高越偏向提示词重绘。
              {mode === 'custom' &&
                '自定义工作流只在使用 {{denoise}} 的输入中应用此数值。'}
            </span>
          </label>
        )}
        <label className="field-label">
          正面提示词
          <textarea
            aria-label="生图正面提示词"
            required
            maxLength={16000}
            rows={5}
            value={request.positive}
            onChange={(e) => field('positive', e.target.value)}
          />
        </label>
        <button
          type="button"
          className="text-button"
          onClick={() => field('positive', shot.imagePrompt)}
        >
          重新带入分镜提示词
        </button>
        {mode !== 'flux' && (
          <label className="field-label">
            负面提示词
            <textarea
              aria-label="生图负面提示词"
              maxLength={16000}
              rows={2}
              value={request.negative}
              onChange={(e) => field('negative', e.target.value)}
            />
          </label>
        )}
        <div className="image-number-grid">
          {(
            [
              { key: 'width', label: '宽度', min: 256, max: 2048, step: 64 },
              { key: 'height', label: '高度', min: 256, max: 2048, step: 64 },
              { key: 'steps', label: '采样步数', min: 1, max: 60, step: 1 },
              { key: 'count', label: '候选数量', min: 1, max: 4, step: 1 },
            ] as const
          ).map((f) => (
            <label className="field-label" key={f.key}>
              {f.label}
              <input
                aria-label={f.label}
                type="number"
                required
                min={f.min}
                max={f.max}
                step={f.step}
                value={request[f.key]}
                onChange={(e) => field(f.key, Number(e.target.value))}
              />
            </label>
          ))}
        </div>
        <label className="field-label">
          随机种子 Seed
          <input
            aria-label="随机种子 Seed"
            type="number"
            required
            min={0}
            max={Number.MAX_SAFE_INTEGER}
            step={1}
            value={request.seed}
            onChange={(e) => field('seed', Number(e.target.value))}
          />
        </label>
        <button
          type="button"
          className="text-button"
          onClick={() =>
            field('seed', Math.floor(Math.random() * 1_000_000_000))
          }
        >
          换一个种子
        </button>
        <button className="button primary generate-image-button" type="submit">
          生成 {request.count} 张候选图
        </button>
        <p className="field-hint">
          使用本机算力。相同参数与种子通常得到相同画面；探索新版本时可换种子。停止等待不会中断
          ComfyUI。
        </p>
        <BatchSubmit
          targets={batchTargets}
          request={{ kind: 'comfy', request: submission }}
          disabled={disabled || !loaded || testing}
          onStart={onBatch}
        />
      </fieldset>
    </form>
  )
}
