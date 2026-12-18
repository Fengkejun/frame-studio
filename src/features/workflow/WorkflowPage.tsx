import { useEffect, useMemo, useRef, useState } from 'react'
import {
  Background,
  Controls,
  MiniMap,
  ReactFlow,
  ReactFlowProvider,
  useReactFlow,
  type Connection,
  type Edge,
  type NodeChange,
  type EdgeChange,
} from '@xyflow/react'
import '@xyflow/react/dist/style.css'
import { isDesktop } from '@/shared/lib/desktop'
import { FlowNode, type CanvasNode } from './FlowNode'
import { NodeInspector } from './NodeInspector'
import {
  allNodeKinds,
  applyRun,
  catalog,
  getStoryboardShots,
  graphError,
  invalidate,
  kinds,
  makeNode,
  makeWorkflow,
  parseWorkflow,
  resolveEdgePorts,
  statusLabels,
  type NodeKind,
  type Provider,
} from './model'
import * as api from './api'
import { errorMessage, listProviders } from './api'
import type { useWorkflow } from './useWorkflow'
import './workflow.css'

const nodeTypes = { agent: FlowNode }
type Controller = ReturnType<typeof useWorkflow>
type Shot = import('./model').Shot

function csvCell(value: string | number) {
  return `"${String(value).replaceAll('"', '""')}"`
}

function exportShotList(name: string, shots: Shot[]) {
  const rows = [
    [
      '镜头 ID',
      '时长（秒）',
      '镜头标题',
      '画面描述',
      '景别与运镜',
      '首帧提示词',
      '视频动作提示词',
      '对白',
    ],
    ...shots.map((shot) => [
      shot.id,
      shot.duration,
      shot.title,
      shot.description,
      shot.camera,
      shot.imagePrompt,
      shot.videoPrompt,
      shot.dialogue,
    ]),
  ]
  const csv = `\uFEFF${rows.map((row) => row.map(csvCell).join(',')).join('\r\n')}`
  const url = URL.createObjectURL(
    new Blob([csv], { type: 'text/csv;charset=utf-8' }),
  )
  const anchor = document.createElement('a')
  anchor.href = url
  anchor.download = `${name.replace(/[<>:"/\\|?*]/g, '-')}-镜头制作清单.csv`
  anchor.click()
  setTimeout(() => URL.revokeObjectURL(url), 2000)
}

function layoutNodes(workflow: import('./model').Workflow) {
  const levels = new Map(workflow.nodes.map((node) => [node.id, 0]))
  for (let pass = 0; pass < workflow.nodes.length; pass++) {
    let changed = false
    for (const edge of workflow.edges) {
      const next = (levels.get(edge.source) ?? 0) + 1
      if ((levels.get(edge.target) ?? 0) < next) {
        levels.set(edge.target, next)
        changed = true
      }
    }
    if (!changed) break
  }
  const rows = new Map<number, number>()
  return {
    ...workflow,
    nodes: workflow.nodes.map((node) => {
      const level = levels.get(node.id) ?? 0
      const row = rows.get(level) ?? 0
      rows.set(level, row + 1)
      return { ...node, position: { x: 80 + level * 340, y: 110 + row * 250 } }
    }),
  }
}
export function WorkflowPage(props: {
  controller: Controller
  onModels: () => void
  modelsRevision: number
}) {
  return (
    <ReactFlowProvider>
      <WorkflowEditor {...props} />
    </ReactFlowProvider>
  )
}
function WorkflowEditor({
  controller: c,
  onModels,
  modelsRevision,
}: {
  controller: Controller
  onModels: () => void
  modelsRevision: number
}) {
  const { workflow: w, busy } = c
  const comfyWorkflowId = w?.id
  const [providers, setProviders] = useState<Provider[]>([])
  const [selected, setSelected] = useState<string[]>([])
  const [selectedEdges, setSelectedEdges] = useState<string[]>([])
  const [tab, setTab] = useState<'shots' | 'video' | 'runs'>('shots')
  const [queuedShots, setQueuedShots] = useState<string[]>([])
  const [comfyJobs, setComfyJobs] = useState<Record<string, api.ComfyJob>>({})
  const [submittingShots, setSubmittingShots] = useState(false)
  const [confirmRun, setConfirmRun] = useState<{ target?: string } | null>(null)
  const reportError = c.setError
  const importInput = useRef<HTMLInputElement>(null)
  const { screenToFlowPosition, fitView } = useReactFlow<CanvasNode>()
  useEffect(() => {
    let alive = true
    listProviders()
      .then((items) => {
        if (alive) setProviders(items)
      })
      .catch(() => {})
    return () => {
      alive = false
    }
  }, [modelsRevision])
  useEffect(() => {
    if (!comfyWorkflowId) return
    let disposed = false
    if (!isDesktop) return
    void api
      .listComfyUiJobs(comfyWorkflowId)
      .then((records) => {
        if (disposed) return
        setComfyJobs((current) => ({
          ...current,
          ...Object.fromEntries(
            records.map(({ shotId, job }) => [
              `${comfyWorkflowId}:${shotId}`,
              job,
            ]),
          ),
        }))
      })
      .catch((error) => {
        if (!disposed) reportError(api.errorMessage(error))
      })
    return () => {
      disposed = true
    }
  }, [comfyWorkflowId, reportError])
  useEffect(() => {
    let disposed = false
    const pending = Object.entries(comfyJobs).filter(
      ([, job]) => job.status === 'queued' || job.status === 'running',
    )
    if (!pending.length) return
    const timer = setTimeout(() => {
      void Promise.all(
        pending.map(async ([jobKey, job]) => {
          try {
            const updated = await api.getComfyUiJob(job.promptId)
            if (!disposed)
              setComfyJobs((current) => ({ ...current, [jobKey]: updated }))
          } catch (error) {
            if (!disposed) reportError(api.errorMessage(error))
          }
        }),
      )
    }, 1500)
    return () => {
      disposed = true
      clearTimeout(timer)
    }
  }, [comfyJobs, reportError])
  const focused = w?.nodes.find((n) => n.id === selected[0]) ?? w?.nodes[0]
  const canvasNodes = useMemo<CanvasNode[]>(
    () =>
      (w?.nodes ?? []).map((n) => ({
        id: n.id,
        type: 'agent',
        position: n.position,
        selected: selected.includes(n.id),
        data: {
          node: n,
          providerName:
            providers.find((p) => p.id === n.config.providerId)?.name ?? '',
          status: c.activeRun?.nodes.find((r) => r.nodeId === n.id)?.status,
        },
      })),
    [w?.nodes, selected, providers, c.activeRun],
  )
  if (!w)
    return (
      <div className="workflow-loading">
        <h1>工作流画布</h1>
        <p>{c.saveState}</p>
        {c.error && <p role="alert">{c.error}</p>}
      </div>
    )

  function add(kind: NodeKind, position?: { x: number; y: number }) {
    if (!w || busy) return
    if (w.nodes.length >= 100) {
      c.setError('每个工作流最多 100 个节点')
      return
    }
    const pos = position ?? {
      x: 80 + (w.nodes.length % 4) * 280,
      y: 380 + Math.floor(w.nodes.length / 4) * 260,
    }
    const node = makeNode(kind, pos.x, pos.y)
    c.change({ ...w, nodes: [...w.nodes, node] })
    setSelected([node.id])
  }
  function validConnection(connection: Edge | Connection) {
    if (!w) return false
    const sourceNode = w.nodes.find((n) => n.id === connection.source)
    const targetNode = w.nodes.find((n) => n.id === connection.target)
    if (!sourceNode || !targetNode) return false
    const resolved = resolveEdgePorts(
      sourceNode.kind,
      targetNode.kind,
      connection.sourceHandle,
      connection.targetHandle,
    )
    if (!resolved) return false
    return !graphError({
      ...w,
      edges: [
        ...w.edges,
        {
          id: 'candidate',
          source: connection.source,
          target: connection.target,
          sourceHandle: resolved.sourcePort.id,
          targetHandle: resolved.targetPort.id,
          dataType: resolved.sourcePort.dataType,
        },
      ],
    })
  }
  function nodesChange(changes: NodeChange<CanvasNode>[]) {
    if (!w || busy) return
    const removed = changes
      .filter((change) => change.type === 'remove')
      .map((change) => change.id)
    if (removed.length) {
      removeNodes(removed)
      return
    }
    const positions = changes.filter((change) => change.type === 'position')
    if (positions.length)
      c.change(
        {
          ...w,
          nodes: w.nodes.map((n) => {
            const change = positions.find((p) => p.id === n.id)
            return change?.position ? { ...n, position: change.position } : n
          }),
        },
        false,
      )
    const selections = changes.filter((change) => change.type === 'select')
    if (selections.length)
      setSelected((ids) => {
        const next = new Set(ids)
        for (const item of selections) {
          if (item.selected) next.add(item.id)
          else next.delete(item.id)
        }
        return [...next]
      })
  }
  function edgesChange(changes: EdgeChange[]) {
    if (!w || busy) return
    const removed = changes
      .filter((change) => change.type === 'remove')
      .map((change) => change.id)
    if (removed.length) {
      const targets = w.edges
        .filter((e) => removed.includes(e.id))
        .map((e) => e.target)
      c.change(
        invalidate(
          { ...w, edges: w.edges.filter((e) => !removed.includes(e.id)) },
          targets,
        ),
      )
    }
    const selections = changes.filter((change) => change.type === 'select')
    if (selections.length)
      setSelectedEdges((ids) => {
        const next = new Set(ids)
        for (const item of selections) {
          if (item.selected) next.add(item.id)
          else next.delete(item.id)
        }
        return [...next]
      })
  }
  function removeNodes(ids: string[]) {
    if (!w || busy) return
    if (w.nodes.length === ids.length) {
      c.setError('请至少保留一个节点')
      return
    }
    const invalid = invalidate(w, ids)
    c.change({
      ...invalid,
      nodes: invalid.nodes.filter((n) => !ids.includes(n.id)),
      edges: invalid.edges.filter(
        (e) => !ids.includes(e.source) && !ids.includes(e.target),
      ),
    })
    setSelected([])
  }
  function duplicate() {
    if (!w || !focused || busy) return
    if (w.nodes.length >= 100) {
      c.setError('每个工作流最多 100 个节点')
      return
    }
    const node = {
      ...focused,
      id: crypto.randomUUID(),
      label: `${focused.label} 副本`,
      position: { x: focused.position.x + 40, y: focused.position.y + 260 },
      output: null,
      stale: false,
    }
    c.change({ ...w, nodes: [...w.nodes, node] })
    setSelected([node.id])
  }
  async function importFile(file?: File) {
    if (!file || busy) return
    try {
      if (file.size > 4_000_000) throw new Error('工作流文件不能超过 4 MB')
      const imported = parseWorkflow(await file.text())
      await c.selectProject({
        ...imported,
        id: crypto.randomUUID(),
        name: `${imported.name}（导入）`,
        updatedAt: Date.now(),
        nodes: imported.nodes.map((n) => ({
          ...n,
          config: { ...n.config, providerId: '' },
          stale: !!n.output,
        })),
      })
      setSelected([])
    } catch (e) {
      c.setError(errorMessage(e))
    }
  }
  function exportFile() {
    const url = URL.createObjectURL(
      new Blob([JSON.stringify(w, null, 2)], { type: 'application/json' }),
    )
    const a = document.createElement('a')
    a.href = url
    a.download = `${w!.name.replace(/[<>:"/\\|?*]/g, '-')}.frame.json`
    a.click()
    setTimeout(() => URL.revokeObjectURL(url), 2000)
  }
  function autoLayout() {
    if (busy || !w) return
    c.change(layoutNodes(w))
    setSelected([])
    requestAnimationFrame(() => void fitView({ padding: 0.2, duration: 250 }))
  }
  function queueAllShots() {
    if (!shots.length) return
    setQueuedShots(shots.map((shot) => shot.id))
    setTab('video')
  }
  function toggleShot(shotId: string) {
    setQueuedShots((items) =>
      items.includes(shotId)
        ? items.filter((id) => id !== shotId)
        : [...items, shotId],
    )
  }
  async function submitVideoQueue(shotIds = queuedShots) {
    if (!w || submittingShots || shotIds.length === 0 || !isDesktop) return
    setSubmittingShots(true)
    c.setError('')
    try {
      await c.save(w)
      const config = await api.getComfyUiConfig()
      if (!config.workflowJson.trim())
        throw new Error('请先在模型连接中粘贴并保存 ComfyUI API 工作流模板。')
      for (const shotId of shotIds) {
        const jobKey = `${w.id}:${shotId}`
        if (
          comfyJobs[jobKey]?.status === 'queued' ||
          comfyJobs[jobKey]?.status === 'running'
        )
          continue
        const shot = shots.find((item) => item.id === shotId)
        if (!shot) continue
        const job = await api.queueComfyUiJob(
          config.workflowJson,
          shot.videoPrompt,
          '',
          w.id,
          shot.id,
        )
        setComfyJobs((current) => ({ ...current, [`${w.id}:${shotId}`]: job }))
      }
    } catch (error) {
      c.setError(api.errorMessage(error))
    } finally {
      setSubmittingShots(false)
    }
  }
  const storyboards = w.nodes.filter(
    (n) => n.kind === 'storyboard' && getStoryboardShots(n).length > 0,
  )
  const shots = storyboards.flatMap((node) => getStoryboardShots(node))
  const totalShotDuration = shots.reduce(
    (total, shot) => total + shot.duration,
    0,
  )
  return (
    <div
      className="workflow-page"
      onKeyDown={(e) => {
        if (
          e.target instanceof HTMLElement &&
          (['INPUT', 'TEXTAREA', 'SELECT'].includes(e.target.tagName) ||
            e.target.isContentEditable)
        )
          return
        if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z') {
          e.preventDefault()
          c.undo(e.shiftKey)
        }
        if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's') {
          e.preventDefault()
          void c.save(w).catch(() => {})
        }
      }}
    >
      <div className="workflow-header">
        <div>
          <p className="eyebrow">STORY WORKSPACE</p>
          <h1>工作流画布</h1>
        </div>
        <div className="workflow-project">
          <label className="sr-only" htmlFor="project-select">
            切换工作流
          </label>
          <select
            id="project-select"
            value={w.id}
            disabled={busy}
            onChange={(e) => {
              const next = c.projects.find((p) => p.id === e.target.value)
              if (next) {
                void c.selectProject(next)
                setSelected([])
                setQueuedShots([])
              }
            }}
          >
            {[w, ...c.projects.filter((p) => p.id !== w.id)].map((p) => (
              <option value={p.id} key={p.id}>
                {p.name}
              </option>
            ))}
          </select>
          <button
            className="small-button"
            disabled={busy}
            onClick={() => {
              void c.selectProject(makeWorkflow())
              setSelected([])
              setQueuedShots([])
            }}
          >
            ＋ 新建工作流
          </button>
        </div>
      </div>
      <div className="workflow-toolbar">
        <input
          className="project-name"
          aria-label="工作流名称"
          value={w.name}
          maxLength={100}
          disabled={busy}
          onChange={(e) => c.change({ ...w, name: e.target.value })}
        />
        <span className="save-state">{c.saveState}</span>
        <div className="toolbar-spacer" />
        <button
          className="small-button"
          disabled={busy || !c.history.past.length}
          onClick={() => c.undo()}
        >
          撤销
        </button>
        <button
          className="small-button"
          disabled={busy || !c.history.future.length}
          onClick={() => c.undo(true)}
        >
          重做
        </button>
        <button
          className="small-button"
          disabled={busy}
          onClick={() => importInput.current?.click()}
        >
          导入
        </button>
        <button className="small-button" onClick={exportFile}>
          导出
        </button>
        <input
          ref={importInput}
          type="file"
          accept=".json"
          hidden
          onChange={(e) => {
            void importFile(e.target.files?.[0])
            e.target.value = ''
          }}
        />
        {busy ? (
          <button className="button secondary" onClick={() => void c.stop()}>
            停止执行
          </button>
        ) : (
          <button
            className="button primary"
            disabled={!isDesktop}
            onClick={() => setConfirmRun({})}
          >
            ▶ 自动编剧与拆镜
          </button>
        )}
      </div>
      {!isDesktop && (
        <div className="preview-strip">
          浏览器画布预览 · 可编辑并本机保存。模型生成和 ComfyUI
          视频任务需使用桌面版。
        </div>
      )}
      {providers.length === 0 && (
        <div className="workflow-notice workflow-start-guide" role="status">
          <div>
            <strong>第一次使用？先连接一个文字模型。</strong>
            <p>
              故事编剧和分镜导演需要文字模型；连接后，在左侧选中创作需求节点写主题，再依次运行故事和分镜。
            </p>
          </div>
          <button className="small-button" onClick={onModels}>
            配置模型连接
          </button>
        </div>
      )}
      {c.error && (
        <div role="alert" className="workflow-error dismissible">
          <span>{c.error}</span>
          <button className="text-button" onClick={() => c.setError('')}>
            关闭
          </button>
        </div>
      )}
      <div className="workflow-body">
        <aside className="node-library" aria-label="节点库">
          <div className="panel-heading">
            <h2>节点库</h2>
            <span className="muted">拖入画布</span>
          </div>
          {kinds.map((kind) => (
            <button
              className="library-node"
              key={kind}
              draggable={!busy}
              disabled={busy}
              onDragStart={(e) => {
                e.dataTransfer.setData('application/frame-node', kind)
                e.dataTransfer.effectAllowed = 'copy'
              }}
              onClick={() => add(kind)}
            >
              <span className="library-mark">{catalog[kind].mark}</span>
              <strong>{catalog[kind].title}</strong>
              <small>{catalog[kind].subtitle}</small>
            </button>
          ))}
          <div className="library-divider" />
          <p className="eyebrow">能力说明</p>
          <div className="future-node" title="当前版本尚未提供图片生成">
            ▧ 图片生成 · 尚未接入
          </div>
          <button
            className="library-node library-video-entry"
            onClick={() => setTab('video')}
            aria-label="打开下方视频工作流"
          >
            <span className="library-mark">▷</span>
            <strong>视频任务队列</strong>
            <small>分镜生成后在下方提交</small>
          </button>
          <div className="future-node">▤ 素材导入与剪辑 · 尚未接入</div>
          <p className="field-hint">先打磨故事，再让每一帧发生。</p>
        </aside>
        <div
          className="canvas-area"
          onDragOver={(e) => {
            e.preventDefault()
            e.dataTransfer.dropEffect = 'copy'
          }}
          onDrop={(e) => {
            e.preventDefault()
            const kind = e.dataTransfer.getData('application/frame-node')
            if (allNodeKinds.includes(kind as NodeKind))
              add(
                kind as NodeKind,
                screenToFlowPosition({ x: e.clientX, y: e.clientY }),
              )
          }}
        >
          <div className="canvas-caption">
            <span className="status-dot" />
            {busy
              ? '执行中 · 画布暂时只读'
              : `${w.nodes.length} 个节点 · ${w.edges.length} 条连接`}
          </div>
          <ReactFlow<CanvasNode>
            key={w.id}
            nodes={canvasNodes}
            edges={w.edges.map((e) => {
              const sourceNode = w.nodes.find((n) => n.id === e.source)
              const targetNode = w.nodes.find((n) => n.id === e.target)
              const resolved =
                sourceNode && targetNode
                  ? resolveEdgePorts(
                      sourceNode.kind,
                      targetNode.kind,
                      e.sourceHandle,
                      e.targetHandle,
                    )
                  : null
              return {
                ...e,
                sourceHandle:
                  resolved?.sourcePort.id ?? e.sourceHandle ?? 'text_out',
                targetHandle:
                  resolved?.targetPort.id ?? e.targetHandle ?? 'text_in',
                selected: selectedEdges.includes(e.id),
                animated:
                  busy &&
                  c.activeRun?.nodes.some(
                    (n) => n.nodeId === e.target && n.status === 'running',
                  ),
              }
            })}
            nodeTypes={nodeTypes}
            onNodesChange={nodesChange}
            onEdgesChange={edgesChange}
            onNodeDragStart={c.checkpoint}
            onConnect={(connection) => {
              const sourceNode = w.nodes.find((n) => n.id === connection.source)
              const targetNode = w.nodes.find((n) => n.id === connection.target)
              const resolved =
                sourceNode && targetNode
                  ? resolveEdgePorts(
                      sourceNode.kind,
                      targetNode.kind,
                      connection.sourceHandle,
                      connection.targetHandle,
                    )
                  : null
              const next = {
                ...w,
                edges: [
                  ...w.edges,
                  {
                    id: crypto.randomUUID(),
                    source: connection.source,
                    target: connection.target,
                    sourceHandle:
                      resolved?.sourcePort.id ??
                      connection.sourceHandle ??
                      undefined,
                    targetHandle:
                      resolved?.targetPort.id ??
                      connection.targetHandle ??
                      undefined,
                    dataType: resolved?.sourcePort.dataType,
                  },
                ],
              }
              const error = graphError(next)
              if (error) c.setError(error)
              else c.change(invalidate(next, [connection.target]))
            }}
            isValidConnection={(connection) => validConnection(connection)}
            nodesDraggable={!busy}
            nodesConnectable={!busy}
            elementsSelectable={!busy}
            deleteKeyCode={busy ? null : ['Backspace', 'Delete']}
            defaultViewport={w.viewport}
            onMoveEnd={(_, viewport) => {
              if (!busy) c.change({ ...w, viewport }, false)
            }}
            onInit={(instance) => {
              void instance.setViewport(w.viewport)
            }}
            minZoom={0.2}
            maxZoom={1.5}
          >
            <Background gap={22} size={1} color="var(--border)" />
            <Controls showInteractive={false} />
            <MiniMap
              nodeColor="var(--accent-soft)"
              maskColor="transparent"
              pannable
              zoomable
            />
          </ReactFlow>
          <div className="canvas-tools">
            <button
              className="small-button"
              disabled={busy}
              onClick={autoLayout}
            >
              自动排版
            </button>
            <button
              className="small-button"
              onClick={() => void fitView({ padding: 0.2, duration: 250 })}
            >
              适应画布
            </button>
            <button
              className="small-button"
              disabled={busy || !focused}
              onClick={duplicate}
            >
              复制节点
            </button>
            <button
              className="small-button"
              disabled={busy || !selected.length}
              onClick={() => removeNodes(selected)}
            >
              删除选中
            </button>
          </div>
        </div>
        {focused && (
          <NodeInspector
            key={`${focused.id}-${focused.output?.id ?? ''}`}
            node={focused}
            providers={providers}
            busy={busy}
            onModels={onModels}
            onChange={(node) =>
              c.change(
                invalidate(
                  {
                    ...w,
                    nodes: w.nodes.map((n) => (n.id === node.id ? node : n)),
                  },
                  [node.id],
                ),
              )
            }
            onOutput={(output) => {
              const next = invalidate(w, [focused.id])
              c.change({
                ...next,
                nodes: next.nodes.map((n) =>
                  n.id === focused.id ? { ...n, output, stale: false } : n,
                ),
              })
            }}
            onRun={() => setConfirmRun({ target: focused.id })}
          />
        )}
      </div>
      <section className="workflow-bottom">
        <div className="bottom-tabs">
          <button
            className={tab === 'shots' ? 'active' : ''}
            onClick={() => setTab('shots')}
          >
            分镜故事板
          </button>
          <button
            className={tab === 'video' ? 'active' : ''}
            onClick={() => setTab('video')}
          >
            视频工作流 <span>{queuedShots.length}</span>
          </button>
          <button
            className={tab === 'runs' ? 'active' : ''}
            onClick={() => setTab('runs')}
          >
            运行记录 <span>{c.runs.length}</span>
          </button>
          <small>
            {shots.length
              ? `${shots.length} 个镜头 · ${totalShotDuration} 秒`
              : '先运行分镜节点'}
          </small>
        </div>
        {tab === 'shots' ? (
          <div className="storyboard-strip">
            {storyboards.length ? (
              storyboards.flatMap((node) =>
                getStoryboardShots(node).map((shot) => (
                  <button
                    key={`${node.id}-${shot.id}`}
                    className="storyboard-card"
                    onClick={() => setSelected([node.id])}
                  >
                    <span>
                      {shot.id} <em>{shot.duration}s</em>
                    </span>
                    <strong>{shot.title}</strong>
                    <p>{shot.description}</p>
                    <small>
                      {node.stale ? '上游已修改 · 待更新' : shot.camera}
                    </small>
                  </button>
                )),
              )
            ) : (
              <div className="storyboard-empty">
                <span>▤</span>
                <div>
                  <strong>每个好故事，从一个镜头开始。</strong>
                  <p>运行分镜节点后，在这里预览镜头顺序、画面与时长。</p>
                </div>
              </div>
            )}
          </div>
        ) : tab === 'video' ? (
          <div className="video-workflow">
            <div className="video-workflow-heading">
              <div>
                <strong>逐镜头视频制作</strong>
                <p>
                  每个镜头可单独入队。ComfyUI
                  模板接收视频动作提示词；首帧图片尚未上传到生成流程。
                </p>
              </div>
              <div className="form-actions">
                <button
                  className="small-button"
                  disabled={!shots.length}
                  onClick={queueAllShots}
                >
                  加入全部镜头
                </button>
                <button
                  className="small-button"
                  disabled={!shots.length}
                  onClick={() => exportShotList(w.name, shots)}
                >
                  导出镜头清单 CSV
                </button>
                <button
                  className="button primary"
                  disabled={!isDesktop || !shots.length || submittingShots}
                  onClick={() =>
                    void submitVideoQueue(shots.map((shot) => shot.id))
                  }
                >
                  {submittingShots
                    ? '提交中…'
                    : `提交全部镜头（${shots.length}）`}
                </button>
                <button
                  className="button secondary"
                  disabled={
                    !isDesktop || !queuedShots.length || submittingShots
                  }
                  onClick={() => void submitVideoQueue()}
                >
                  {`提交选中队列（${queuedShots.length}）`}
                </button>
              </div>
            </div>
            {!shots.length ? (
              <div className="storyboard-empty">
                <span>▷</span>
                <div>
                  <strong>先生成分镜，再逐镜头准备视频。</strong>
                  <p>
                    分镜输出包含画面描述、运镜、首帧提示词和视频动作提示词。
                  </p>
                </div>
              </div>
            ) : (
              <div className="video-shot-list">
                {storyboards.flatMap((node) =>
                  getStoryboardShots(node).map((shot, index) => (
                    <article
                      className="video-shot-card"
                      key={`${node.id}-${shot.id}`}
                    >
                      <div className="video-shot-meta">
                        <span className="badge">镜头 {index + 1}</span>
                        <strong>{shot.title}</strong>
                        <span>{shot.duration} 秒</span>
                        <span className="badge">
                          {comfyJobs[`${w.id}:${shot.id}`]
                            ? {
                                queued: '排队中',
                                running: '生成中',
                                succeeded: '已完成',
                                failed: '失败',
                              }[comfyJobs[`${w.id}:${shot.id}`]!.status]
                            : node.stale
                              ? '分镜待更新'
                              : '待生成视频'}
                        </span>
                      </div>
                      <p>{shot.description}</p>
                      <div className="video-prompts">
                        <section>
                          <h3>首帧画面提示词</h3>
                          <p>{shot.imagePrompt}</p>
                        </section>
                        <section>
                          <h3>视频动作与运镜提示词</h3>
                          <p>{shot.videoPrompt}</p>
                        </section>
                      </div>
                      <div className="video-shot-actions">
                        <small className="field-hint">
                          {shot.id} · {shot.camera}
                        </small>
                        <button
                          className={`small-button ${queuedShots.includes(shot.id) ? 'is-queued' : ''}`}
                          onClick={() => toggleShot(shot.id)}
                        >
                          {queuedShots.includes(shot.id)
                            ? '已加入视频队列'
                            : '加入视频队列'}
                        </button>
                      </div>
                      {comfyJobs[`${w.id}:${shot.id}`]?.error && (
                        <p className="workflow-error">
                          {comfyJobs[`${w.id}:${shot.id}`]!.error}
                        </p>
                      )}
                      {!!comfyJobs[`${w.id}:${shot.id}`]?.outputs.length && (
                        <div className="comfy-output-list">
                          {comfyJobs[`${w.id}:${shot.id}`]!.outputs.map(
                            (output) => (
                              <span
                                className="badge"
                                key={`${output.subfolder}/${output.filename}`}
                              >
                                {output.filename}
                              </span>
                            ),
                          )}
                        </div>
                      )}
                    </article>
                  )),
                )}
              </div>
            )}
            <p className="workflow-notice">
              任务会逐镜头提交至本机 ComfyUI
              并轮询状态。生成产物目前只显示服务器返回的文件名，不会自动下载到素材库；首帧上传、文件预览、版本管理和成片合成尚未实现。
            </p>
          </div>
        ) : (
          <div className="run-history">
            {!c.runs.length && (
              <p className="empty-copy">
                还没有运行记录。每次执行都会保留当时的参数和输出。
              </p>
            )}
            {c.runs.map((r) => (
              <details key={r.id} open={r.id === c.activeRun?.id}>
                <summary>
                  <span
                    className={`badge ${r.status === 'failed' ? 'danger' : ''}`}
                  >
                    {statusLabels[r.status]}
                  </span>
                  <time>{new Date(r.startedAt).toLocaleString('zh-CN')}</time>
                  <span>{r.nodes.length} 个节点</span>
                </summary>
                {r.nodes.map((n) => (
                  <div className="run-node" key={n.nodeId}>
                    <strong>
                      {r.snapshot.nodes.find((s) => s.id === n.nodeId)?.label}
                    </strong>
                    <span>{statusLabels[n.status]}</span>
                    {n.message && <p>{n.message}</p>}
                    {n.output && (
                      <details>
                        <summary>查看结果</summary>
                        <pre>{JSON.stringify(n.output.value, null, 2)}</pre>
                      </details>
                    )}
                  </div>
                ))}
                {r.status !== 'running' && (
                  <button
                    className="small-button"
                    disabled={busy}
                    onClick={() => {
                      void c.selectProject({
                        ...applyRun(r.snapshot, r),
                        id: crypto.randomUUID(),
                        name: `${r.snapshot.name}（运行副本）`,
                        updatedAt: Date.now(),
                      })
                      setSelected([])
                    }}
                  >
                    从此记录创建副本
                  </button>
                )}
              </details>
            ))}
          </div>
        )}
      </section>
      {confirmRun && (
        <div className="run-confirm-backdrop">
          <div
            className="run-confirm"
            role="dialog"
            aria-modal="true"
            aria-labelledby="run-title"
          >
            <p className="eyebrow">READY TO CREATE</p>
            <h2 id="run-title">
              {confirmRun.target ? '运行选中节点' : 'AI 自动编剧与拆镜'}
            </h2>
            <p>
              {confirmRun.target
                ? '将使用上游已确认的结果，执行这个节点。'
                : '按连接顺序重新执行全部节点。若要保留已编辑结果，请使用「运行当前节点」。'}
            </p>
            <p className="field-hint">
              云端请求可能产生费用。失败不会自动重试；本次结果会保存为独立运行记录。
            </p>
            <div className="form-actions">
              <button
                className="button secondary"
                autoFocus
                onClick={() => setConfirmRun(null)}
              >
                返回编辑
              </button>
              <button
                className="button primary"
                onClick={() => {
                  const target = confirmRun.target
                  setConfirmRun(null)
                  setTab('runs')
                  void c.run(target)
                }}
              >
                开始执行
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  )
}
