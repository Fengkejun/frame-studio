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
  applyRun,
  catalog,
  graphError,
  invalidate,
  kinds,
  makeNode,
  makeWorkflow,
  makeStarterWorkflow,
  parseWorkflow,
  statusLabels,
  type NodeKind,
  type Provider,
} from './model'
import {
  errorMessage,
  exportProjectBundle,
  importProjectBundle,
  listProviders,
} from './api'
import type { useWorkflow } from './useWorkflow'
import { useMedia } from './useMedia'
import * as api from './mediaApi'
import { ImageStudio, type ShotTarget } from './ImageStudio'
import { VideoStudio } from './VideoStudio'
import { TimelineStudio } from './TimelineStudio'
import { AssetImage } from './AssetImage'
import { BackupPanel } from './BackupPanel'
import { ProductionSettings } from './ProductionSettings'
import './workflow.css'
import { ContextMenu, type ContextAction } from '@/shared/ui/ContextMenu'

const nodeTypes = { agent: FlowNode }
type Controller = ReturnType<typeof useWorkflow>
export function WorkflowPage(props: {
  controller: Controller
  onModels: () => void
  modelsRevision: number
  initialTab?: 'shots' | 'images' | 'videos' | 'timeline'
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
  initialTab = 'shots',
}: {
  controller: Controller
  onModels: () => void
  modelsRevision: number
  initialTab?: 'shots' | 'images' | 'videos' | 'timeline'
}) {
  const { workflow: w, busy } = c
  const [providers, setProviders] = useState<Provider[]>([])
  const [measurements, setMeasurements] = useState<
    Record<string, { width: number; height: number }>
  >({})
  const [selected, setSelected] = useState<string[]>([])
  const [selectedEdges, setSelectedEdges] = useState<string[]>([])
  const [contextMenu, setContextMenu] = useState<{
    x: number
    y: number
    nodeId?: string
  } | null>(null)
  const [tab, setTab] = useState<
    'shots' | 'runs' | 'images' | 'videos' | 'timeline'
  >(initialTab)
  const [mediaTarget, setMediaTarget] = useState<ShotTarget | null>(null)
  const media = useMedia(w?.id)
  const [confirmRun, setConfirmRun] = useState<{ target?: string } | null>(null)
  const importInput = useRef<HTMLInputElement>(null)
  const [bundleBusy, setBundleBusy] = useState(false)
  const [bundleNotice, setBundleNotice] = useState('')
  const { screenToFlowPosition, fitView } = useReactFlow<CanvasNode>()
  const bottomPanel = useRef<HTMLElement>(null)
  useEffect(() => {
    if (tab === 'images' || tab === 'videos' || tab === 'timeline')
      bottomPanel.current?.scrollIntoView({
        block: 'start',
        behavior: 'smooth',
      })
  }, [tab])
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
  const focused = w?.nodes.find((n) => n.id === selected[0]) ?? w?.nodes[0]
  const canvasNodes = useMemo<CanvasNode[]>(
    () =>
      (w?.nodes ?? []).map((n) => ({
        id: n.id,
        type: 'agent',
        position: n.position,
        selected: selected.includes(n.id),
        measured: measurements[`${w?.id}:${n.id}`],
        data: {
          node: n,
          providerName:
            providers.find((p) => p.id === n.config.providerId)?.name ?? '',
          status:
            c.activeRun?.status === 'running'
              ? c.activeRun.nodes.find((r) => r.nodeId === n.id)?.status
              : undefined,
        },
      })),
    [w?.id, w?.nodes, selected, providers, c.activeRun, measurements],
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
    return !graphError({
      ...w,
      edges: [
        ...w.edges,
        {
          id: 'candidate',
          source: connection.source,
          target: connection.target,
        },
      ],
    })
  }
  function nodesChange(changes: NodeChange<CanvasNode>[]) {
    if (!w) return
    const dimensions = changes.filter((change) => change.type === 'dimensions')
    // Controlled nodes must keep measured dimensions when data/selection changes.
    // Otherwise React Flow clears them while ResizeObserver may see no size change.
    if (dimensions.length)
      setMeasurements((previous) => {
        let changed = false
        const next = { ...previous }
        for (const change of dimensions) {
          if (!change.dimensions) continue
          const key = `${w.id}:${change.id}`
          if (
            previous[key]?.width !== change.dimensions.width ||
            previous[key]?.height !== change.dimensions.height
          ) {
            next[key] = change.dimensions
            changed = true
          }
        }
        return changed ? next : previous
      })
    if (busy) return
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
  function duplicate(source = focused) {
    if (!w || !source || busy) return
    if (w.nodes.length >= 100) {
      c.setError('每个工作流最多 100 个节点')
      return
    }
    const node = {
      ...source,
      id: crypto.randomUUID(),
      label: `${source.label} 副本`,
      position: { x: source.position.x + 40, y: source.position.y + 260 },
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
  async function exportBundle() {
    if (!w || busy || bundleBusy) return
    setBundleBusy(true)
    setBundleNotice('')
    try {
      await c.save(w)
      const path = await exportProjectBundle(w.id)
      if (path) setBundleNotice(`项目包已保存：${path}`)
    } catch (error) {
      c.setError(errorMessage(error))
    } finally {
      setBundleBusy(false)
    }
  }
  async function importBundle() {
    if (busy || bundleBusy) return
    setBundleBusy(true)
    setBundleNotice('')
    try {
      // Persist edits before the restored project becomes the active canvas.
      if (w) await c.save(w)
      const imported = await importProjectBundle()
      if (imported) {
        await c.selectProject(imported)
        setSelected([])
        setBundleNotice(`已恢复项目：${imported.name}`)
      }
    } catch (error) {
      c.setError(errorMessage(error))
    } finally {
      setBundleBusy(false)
    }
  }
  const storyboards = w.nodes.filter(
    (n) => n.kind === 'storyboard' && n.output && 'shots' in n.output.value,
  )
  const imageSource =
    focused?.kind === 'image'
      ? w.nodes.find((node) =>
          w.edges.some(
            (edge) => edge.target === focused.id && edge.source === node.id,
          ),
        )
      : undefined
  const imageShots =
    imageSource?.output?.value && 'shots' in imageSource.output.value
      ? imageSource.output.value.shots
      : []
  const imageReady = imageShots.filter((shot) =>
    media.frames.some(
      (frame) =>
        frame.context.nodeId === imageSource?.id &&
        frame.context.artifactId === imageSource?.output?.id &&
        frame.context.shotId === shot.id,
    ),
  ).length
  const videoSource =
    focused?.kind === 'video'
      ? w.nodes.find((node) =>
          w.edges.some(
            (edge) => edge.target === focused.id && edge.source === node.id,
          ),
        )
      : undefined
  const videoStoryboard =
    videoSource?.kind === 'storyboard'
      ? videoSource
      : videoSource
        ? w.nodes.find((node) =>
            w.edges.some(
              (edge) =>
                edge.target === videoSource.id && edge.source === node.id,
            ),
          )
        : undefined
  const videoFrames =
    videoSource?.output?.value && 'frames' in videoSource.output.value
      ? videoSource.output.value.frames
      : []
  const videoShots =
    videoStoryboard?.output && 'shots' in videoStoryboard.output.value
      ? videoStoryboard.output.value.shots
      : []
  const videoReady = videoShots.filter((shot) =>
    media.selectedVideos.some(
      (selected) =>
        selected.context.nodeId === videoStoryboard?.id &&
        selected.context.artifactId === videoStoryboard?.output?.id &&
        media.videoAssets.some(
          (asset) =>
            asset.versionId === selected.versionId &&
            (asset.sequence
              ? asset.sequence.shotIds.includes(shot.id) &&
                (!asset.firstFrameVersionId ||
                  media.frames.some(
                    (f) =>
                      api.sameShot(f.context, asset.context) &&
                      f.versionId === asset.firstFrameVersionId,
                  ))
              : selected.context.shotId === shot.id &&
                videoFrames.some(
                  (f) =>
                    f.shotId === shot.id &&
                    f.versionId === asset.firstFrameVersionId,
                )),
        ),
    ),
  ).length
  const contextNode = w.nodes.find((n) => n.id === contextMenu?.nodeId)
  const contextActions: ContextAction[] = contextNode
    ? [
        {
          label: '查看节点详情',
          run: () => {
            setSelected([contextNode.id])
            setTab('shots')
          },
        },
        {
          label: '创建节点副本',
          disabled: busy,
          run: () => duplicate(contextNode),
        },
        {
          label: '运行此节点…',
          disabled: busy || !isDesktop,
          run: () => setConfirmRun({ target: contextNode.id }),
        },
        {
          label: '删除此节点',
          disabled: busy || w.nodes.length <= 1,
          danger: true,
          run: () => removeNodes([contextNode.id]),
        },
      ]
    : [
        {
          label: '适应全部节点',
          run: () => {
            void fitView({ padding: 0.2, duration: 250 })
          },
        },
        {
          label: '全选节点',
          disabled: busy,
          run: () => setSelected(w.nodes.map((n) => n.id)),
        },
        {
          label: '撤销画布修改',
          disabled: busy || !c.history.past.length,
          run: () => c.undo(),
        },
        {
          label: '重做画布修改',
          disabled: busy || !c.history.future.length,
          run: () => c.undo(true),
        },
        ...kinds.map((kind) => ({
          label: `添加${catalog[kind].title}`,
          disabled: busy,
          run: () =>
            add(
              kind,
              contextMenu ? screenToFlowPosition(contextMenu) : undefined,
            ),
        })),
      ]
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
        <h1>工作流画布</h1>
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
            }}
          >
            ＋ 新建工作流
          </button>
          <button
            className="small-button"
            disabled={busy}
            onClick={() => {
              const providerId =
                w.nodes.find((node) => node.kind === 'story')?.config
                  .providerId || ''
              void c.selectProject(makeStarterWorkflow(providerId))
              setSelected([])
            }}
          >
            ＋ 完整模板
          </button>
          <button
            className="small-button"
            disabled={busy || c.defaultId === w.id}
            onClick={() => void c.makeDefault()}
          >
            {c.defaultId === w.id ? '✓ 默认工作流' : '设为默认工作流'}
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
        <span className="save-state" title={bundleNotice}>
          {bundleNotice || c.saveState}
        </span>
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
        {isDesktop && (
          <>
            <button
              className="small-button"
              disabled={busy || bundleBusy}
              onClick={() => void importBundle()}
            >
              导入项目包
            </button>
            <button
              className="small-button"
              disabled={busy || bundleBusy}
              onClick={() => void exportBundle()}
            >
              {bundleBusy ? '处理中…' : '导出项目包'}
            </button>
          </>
        )}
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
            ▶ 运行工作流
          </button>
        )}
      </div>
      {isDesktop && (
        <BackupPanel
          key={w.id}
          workflow={w}
          disabled={busy || bundleBusy}
          onSave={c.save}
          onRestore={async (restored) => {
            await c.selectProject(restored)
            setSelected([])
            setMediaTarget(null)
            setBundleNotice(`已恢复项目：${restored.name}`)
          }}
        />
      )}
      <ProductionSettings
        workflow={w}
        disabled={busy || bundleBusy}
        onChange={c.change}
      />
      {!isDesktop && (
        <div className="preview-strip">
          浏览器画布预览 · 支持编辑和本机保存。真实模型调用请在桌面应用中运行。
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
          <button className="library-node" onClick={() => setTab('images')}>
            <span className="library-mark">▧</span>
            <strong>镜头首帧</strong>
            <small>云端或本机生图与本地素材</small>
          </button>
          <button className="library-node" onClick={() => setTab('videos')}>
            <span className="library-mark">▷</span>
            <strong>镜头视频</strong>
            <small>首帧图生视频与片段版本</small>
          </button>
          <button className="library-node" onClick={() => setTab('timeline')}>
            <span className="library-mark">▤</span>
            <strong>剪辑与合成</strong>
            <small>排列镜头、字幕、音乐与 MP4 导出</small>
          </button>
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
            if (kinds.includes(kind as NodeKind))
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
            onNodeContextMenu={(event, node) => {
              event.preventDefault()
              setContextMenu({
                x: event.clientX,
                y: event.clientY,
                nodeId: node.id,
              })
            }}
            onPaneContextMenu={(event) => {
              event.preventDefault()
              setContextMenu({ x: event.clientX, y: event.clientY })
            }}
            key={w.id}
            nodes={canvasNodes}
            edges={w.edges.map((e) => ({
              ...e,
              sourceHandle: 'output',
              targetHandle: 'input',
              selected: selectedEdges.includes(e.id),
              animated:
                busy &&
                c.activeRun?.nodes.some(
                  (n) => n.nodeId === e.target && n.status === 'running',
                ),
            }))}
            nodeTypes={nodeTypes}
            onNodesChange={nodesChange}
            onEdgesChange={edgesChange}
            onNodeDragStart={c.checkpoint}
            onConnect={(connection) => {
              const next = {
                ...w,
                edges: [
                  ...w.edges,
                  {
                    id: crypto.randomUUID(),
                    source: connection.source,
                    target: connection.target,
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
            minZoom={0.2}
            maxZoom={1.5}
            fitView
            fitViewOptions={{ padding: 0.16 }}
          >
            <Background gap={22} size={1} color="var(--border)" />
            <Controls showInteractive={false} />
            <MiniMap
              position="top-right"
              nodeColor="var(--accent)"
              maskColor="transparent"
              pannable
              zoomable
            />
          </ReactFlow>
          <div className="canvas-tools">
            <button
              className="small-button"
              onClick={() => void fitView({ padding: 0.2, duration: 250 })}
            >
              适应画布
            </button>
            <button
              className="small-button"
              disabled={busy || !focused}
              onClick={() => duplicate()}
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
            imageProgress={{ ready: imageReady, total: imageShots.length }}
            videoProgress={{ ready: videoReady, total: videoShots.length }}
            onImages={() => {
              if (imageSource && imageShots.length) {
                const missing = imageShots.find(
                  (shot) =>
                    !media.frames.some(
                      (frame) =>
                        frame.context.nodeId === imageSource.id &&
                        frame.context.artifactId === imageSource.output?.id &&
                        frame.context.shotId === shot.id,
                    ),
                )
                setMediaTarget({
                  nodeId: imageSource.id,
                  shotId: (missing ?? imageShots[0])!.id,
                })
              }
              setTab('images')
            }}
            onVideos={() => {
              if (videoStoryboard && videoFrames.length) {
                const missing = videoFrames.find(
                  (frame) =>
                    !media.selectedVideos.some(
                      (selected) =>
                        selected.context.nodeId === videoStoryboard.id &&
                        selected.context.artifactId ===
                          videoStoryboard.output?.id &&
                        selected.context.shotId === frame.shotId,
                    ),
                )
                setMediaTarget({
                  nodeId: videoStoryboard.id,
                  shotId: (missing ?? videoFrames[0])!.shotId,
                })
              }
              setTab('videos')
            }}
            onTimeline={() => setTab('timeline')}
          />
        )}
      </div>
      <section className="workflow-bottom" ref={bottomPanel}>
        <div className="bottom-tabs">
          <button
            className={tab === 'shots' ? 'active' : ''}
            onClick={() => setTab('shots')}
          >
            分镜故事板
          </button>
          <button
            className={tab === 'runs' ? 'active' : ''}
            onClick={() => setTab('runs')}
          >
            运行记录 <span>{c.runs.length}</span>
          </button>
          <button
            className={tab === 'images' ? 'active' : ''}
            onClick={() => setTab('images')}
          >
            首帧与素材 {media.running && <span>生成中</span>}
          </button>
          <button
            className={tab === 'videos' ? 'active' : ''}
            onClick={() => setTab('videos')}
          >
            镜头视频 {media.videoRunning && <span>生成中</span>}
          </button>
          <button
            className={tab === 'timeline' ? 'active' : ''}
            onClick={() => setTab('timeline')}
          >
            时间线与导出
          </button>
          <small>结果按版本保留在运行记录中</small>
        </div>
        {tab === 'shots' ? (
          <div className="storyboard-strip">
            {storyboards.length ? (
              storyboards.flatMap((node) =>
                node.output && 'shots' in node.output.value
                  ? node.output.value.shots.map((shot) => (
                      <article
                        key={`${node.id}-${shot.id}`}
                        className="storyboard-card"
                      >
                        <span>
                          {shot.id} <em>{shot.duration}s</em>
                        </span>
                        <strong>{shot.title}</strong>
                        <p>{shot.description}</p>
                        <small>
                          {node.stale ? '上游已修改 · 待更新' : shot.camera}
                        </small>
                        {media.frames
                          .filter(
                            (f) =>
                              f.context.nodeId === node.id &&
                              f.context.artifactId === node.output?.id &&
                              f.context.shotId === shot.id,
                          )
                          .map((f) => (
                            <div
                              className="shot-frame-preview"
                              key={f.versionId}
                            >
                              <AssetImage
                                versionId={f.versionId}
                                alt={`${shot.title} 首帧`}
                              />
                            </div>
                          ))}
                        <div className="shot-actions">
                          <button
                            className="text-button"
                            onClick={() => setSelected([node.id])}
                          >
                            查看分镜
                          </button>
                          <button
                            className="small-button"
                            disabled={busy || node.stale}
                            onClick={() => {
                              setMediaTarget({
                                nodeId: node.id,
                                shotId: shot.id,
                              })
                              setTab('images')
                            }}
                          >
                            制作首帧
                          </button>
                          <button
                            className="small-button"
                            disabled={busy || node.stale}
                            onClick={() => {
                              setMediaTarget({
                                nodeId: node.id,
                                shotId: shot.id,
                              })
                              setTab('videos')
                            }}
                          >
                            制作视频
                          </button>
                        </div>
                      </article>
                    ))
                  : [],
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
        ) : tab === 'images' ? (
          <ImageStudio
            key={w.id}
            workflow={w}
            target={mediaTarget}
            onTarget={setMediaTarget}
            media={media}
            busy={busy}
            save={c.save}
            onFrameSelected={(context, versionId) => {
              if (
                media.frames.some(
                  (frame) =>
                    frame.context.nodeId === context.nodeId &&
                    frame.context.artifactId === context.artifactId &&
                    frame.context.shotId === context.shotId &&
                    frame.versionId === versionId,
                )
              )
                return
              const images = w.edges
                .filter((edge) => edge.source === context.nodeId)
                .map((edge) => edge.target)
              if (
                images.some((id) =>
                  w.nodes.some((node) => node.id === id && node.output),
                )
              )
                c.change(invalidate(w, images))
            }}
          />
        ) : tab === 'videos' ? (
          <VideoStudio
            key={w.id}
            workflow={w}
            target={mediaTarget}
            onTarget={setMediaTarget}
            media={media}
            busy={busy}
            save={c.save}
            onImages={() => setTab('images')}
            onClipSelected={(context, versionId) => {
              if (
                media.selectedVideos.some(
                  (selected) =>
                    api.sameShot(selected.context, context) &&
                    selected.versionId === versionId,
                )
              )
                return
              const videoNodes = w.nodes
                .filter(
                  (node) =>
                    node.kind === 'video' &&
                    w.edges.some(
                      (edge) =>
                        w.nodes.some(
                          (image) =>
                            image.id === edge.source &&
                            image.kind === 'image' &&
                            w.edges.some(
                              (upstream) =>
                                upstream.source === context.nodeId &&
                                upstream.target === image.id,
                            ),
                        ) && edge.target === node.id,
                    ),
                )
                .map((node) => node.id)
              if (
                videoNodes.some((id) =>
                  w.nodes.some((node) => node.id === id && node.output),
                )
              )
                c.change(invalidate(w, videoNodes))
            }}
          />
        ) : tab === 'timeline' ? (
          <TimelineStudio
            key={w.id}
            workflow={w}
            media={media}
            save={c.save}
            onVideos={() => setTab('videos')}
          />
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
      {contextMenu && (
        <ContextMenu
          {...contextMenu}
          label={contextNode ? '节点操作' : '画布操作'}
          actions={contextActions}
          onClose={() => setContextMenu(null)}
        />
      )}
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
              {confirmRun.target ? '运行选中节点' : '运行整个工作流'}
            </h2>
            <p>
              {confirmRun.target
                ? '将使用上游已确认的结果，执行这个节点。'
                : '按连接顺序重新执行全部节点。新分镜生成后，图片节点会等待你为每个镜头确认首帧。若要保留已编辑结果，请使用「运行当前节点」。'}
            </p>
            <p className="field-hint">
              {confirmRun.target &&
              w.nodes.find((n) => n.id === confirmRun.target)?.kind === 'image'
                ? '图片节点只汇集已选择的本地首帧版本，不会发起云端生图请求。'
                : '云端请求可能产生费用。失败不会自动重试；本次结果会保存为独立运行记录。'}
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
