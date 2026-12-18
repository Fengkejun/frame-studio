import {
  allNodeKinds,
  nodeCatalog,
  outputSchemas,
  resolveEdgePorts,
  textKinds,
  validateWorkflowGraph,
  workflowSchema,
  type Artifact,
  type NodeKind,
  type Shot,
  type TextNodeKind,
  type Workflow,
  type WorkflowEdge,
  type WorkflowNode,
} from '@/shared/schemas/workflow'

export {
  allNodeKinds,
  nodeCatalog,
  outputSchemas,
  resolveEdgePorts,
  workflowSchema,
  type Artifact,
  type NodeKind,
  type Shot,
  type TextNodeKind,
  type Workflow,
  type WorkflowEdge,
  type WorkflowNode,
}

export const kinds = textKinds
export const catalog = nodeCatalog

export interface Provider {
  id: string
  name: string
  kind: 'ollama' | 'openai'
  baseUrl: string
  model: string
  hasKey: boolean
}
export interface NodeRun {
  nodeId: string
  status: string
  message: string
  output: Artifact | null
}
export interface RunRecord {
  id: string
  workflowId: string
  startedAt: number
  finishedAt: number | null
  status: string
  snapshot: Workflow
  providers: Provider[]
  nodes: NodeRun[]
}
// Assets are stored as content-addressed files. Graphs bind immutable asset IDs, never base64 media.
export interface AssetReference {
  assetId: string
  versionId: string
  kind: 'image' | 'video' | 'audio'
  role: 'reference' | 'firstFrame' | 'clip'
}

export const statusLabels: Record<string, string> = {
  pending: '等待中',
  running: '执行中',
  succeeded: '已完成',
  failed: '失败',
  cancelled: '已停止',
  interrupted: '执行中断',
  unknown: '结果待核实',
  skipped: '未执行',
}

export function makeNode(kind: NodeKind, x = 80, y = 120): WorkflowNode {
  return {
    id: crypto.randomUUID(),
    kind,
    label: nodeCatalog[kind].title,
    position: { x, y },
    config: {
      text: '',
      providerId: '',
      instructions: '',
      temperature: 0.7,
      shotCount: 3,
      duration: 15,
    },
    output: null,
    stale: false,
  }
}

export function makeWorkflow(): Workflow {
  const nodes = [
    makeNode('brief', 40, 140),
    makeNode('story', 340, 140),
    makeNode('storyboard', 640, 140),
  ]
  return {
    schemaVersion: 2,
    id: crypto.randomUUID(),
    name: '未命名故事',
    nodes,
    edges: [
      {
        id: crypto.randomUUID(),
        source: nodes[0]!.id,
        target: nodes[1]!.id,
        sourceHandle: 'text_out',
        targetHandle: 'text_in',
        dataType: 'text',
      },
      {
        id: crypto.randomUUID(),
        source: nodes[1]!.id,
        target: nodes[2]!.id,
        sourceHandle: 'story_out',
        targetHandle: 'story_in',
        dataType: 'story',
      },
    ],
    viewport: { x: 0, y: 0, zoom: 0.8 },
    updatedAt: Date.now(),
  }
}

export function compatible(
  source: NodeKind,
  target: NodeKind,
  sourceHandle?: string | null,
  targetHandle?: string | null,
): boolean {
  return resolveEdgePorts(source, target, sourceHandle, targetHandle) !== null
}

export function graphError(w: Workflow): string | null {
  return validateWorkflowGraph(w)
}

export function invalidate(w: Workflow, changed: string[]): Workflow {
  const affected = new Set(changed)
  let size = 0
  while (size !== affected.size) {
    size = affected.size
    w.edges.forEach((e) => {
      if (affected.has(e.source)) affected.add(e.target)
    })
  }
  return {
    ...w,
    nodes: w.nodes.map((n) =>
      affected.has(n.id) && n.output ? { ...n, stale: true } : n,
    ),
  }
}

export function applyRun(w: Workflow, run: RunRecord): Workflow {
  const outputs = run.nodes.filter((n) => n.output)
  const changed = invalidate(
    w,
    outputs.map((n) => n.nodeId),
  )
  return {
    ...changed,
    nodes: changed.nodes.map((n) => {
      const result = outputs.find((r) => r.nodeId === n.id)
      return result?.output ? { ...n, output: result.output, stale: false } : n
    }),
  }
}

export function parseWorkflow(json: string): Workflow {
  if (new TextEncoder().encode(json).length > 4_000_000)
    throw new Error('工作流文件不能超过 4 MB')
  const w = workflowSchema.parse(JSON.parse(json))
  const error = graphError(w)
  if (error) throw new Error(error)
  return w
}

export function getStoryboardShots(node: WorkflowNode): Shot[] {
  const v = node.output?.value
  if (!v || !('shots' in v) || !Array.isArray(v.shots)) return []
  return v.shots as Shot[]
}

export function outputSummary(node: WorkflowNode): string {
  const v = node.output?.value
  if (!v)
    return node.kind === 'brief'
      ? node.config.text || '写下你想讲述的故事…'
      : '连接模型后，等待你的第一次创作'
  const shots = getStoryboardShots(node)
  if (shots.length > 0)
    return `${shots.length} 个镜头 · ${shots.reduce((a, s) => a + s.duration, 0)} 秒`
  if ('title' in v && typeof v.title === 'string') return v.title
  if ('text' in v && typeof v.text === 'string') return v.text
  if ('assetIds' in v && Array.isArray(v.assetIds))
    return `已生成 ${v.assetIds.length} 份素材`
  return '已就绪'
}
