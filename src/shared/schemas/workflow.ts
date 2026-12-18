import { z } from 'zod'

export const textKinds = ['brief', 'story', 'storyboard', 'prompt'] as const
export const allNodeKinds = [
  'brief',
  'story',
  'storyboard',
  'prompt',
  'character',
  'style',
  'image_gen',
  'video_gen',
  'audio_gen',
  'director_3d',
  'group',
] as const

export type NodeKind = (typeof allNodeKinds)[number]
export type TextNodeKind = (typeof textKinds)[number]

export const portDataTypes = [
  'text',
  'story',
  'storyboard',
  'character',
  'image',
  'video',
  'audio',
  'style',
  'pose3d',
  'any',
] as const
export type PortDataType = (typeof portDataTypes)[number]

export interface PortSpec {
  id: string
  label: string
  dataType: PortDataType
  maxConnections: number
}

export const nodeCatalog: Record<
  NodeKind,
  {
    title: string
    subtitle: string
    mark: string
    inputs: PortSpec[]
    outputs: PortSpec[]
  }
> = {
  brief: {
    title: '创作需求',
    subtitle: '描述主题、人物与风格',
    mark: '01',
    inputs: [],
    outputs: [
      { id: 'text_out', label: '文本', dataType: 'text', maxConnections: 32 },
    ],
  },
  story: {
    title: '故事编剧',
    subtitle: '生成完整剧情与角色设定',
    mark: '02',
    inputs: [
      { id: 'text_in', label: '需求', dataType: 'text', maxConnections: 1 },
      {
        id: 'char_refs',
        label: '角色锚点',
        dataType: 'character',
        maxConnections: 8,
      },
      { id: 'style_in', label: '风格', dataType: 'style', maxConnections: 4 },
    ],
    outputs: [
      { id: 'story_out', label: '故事', dataType: 'story', maxConnections: 32 },
      { id: 'text_out', label: '文本', dataType: 'text', maxConnections: 32 },
    ],
  },
  storyboard: {
    title: '分镜导演',
    subtitle: '拆解镜头、运镜与提示词',
    mark: '03',
    inputs: [
      { id: 'story_in', label: '故事', dataType: 'story', maxConnections: 1 },
      {
        id: 'char_refs',
        label: '角色锚点',
        dataType: 'character',
        maxConnections: 8,
      },
      { id: 'style_in', label: '风格', dataType: 'style', maxConnections: 4 },
    ],
    outputs: [
      {
        id: 'storyboard_out',
        label: '分镜',
        dataType: 'storyboard',
        maxConnections: 32,
      },
    ],
  },
  prompt: {
    title: '提示词助手',
    subtitle: '优化正面与负面提示词',
    mark: '✦',
    inputs: [
      { id: 'text_in', label: '文本', dataType: 'text', maxConnections: 1 },
      { id: 'story_in', label: '故事', dataType: 'story', maxConnections: 1 },
      {
        id: 'storyboard_in',
        label: '分镜',
        dataType: 'storyboard',
        maxConnections: 1,
      },
      {
        id: 'char_refs',
        label: '角色锚点',
        dataType: 'character',
        maxConnections: 8,
      },
      { id: 'style_in', label: '风格', dataType: 'style', maxConnections: 4 },
    ],
    outputs: [
      { id: 'text_out', label: '提示词', dataType: 'text', maxConnections: 32 },
    ],
  },
  character: {
    title: '角色锚点',
    subtitle: '锁定角色三视图、DNA与音色',
    mark: '角',
    inputs: [
      { id: 'text_in', label: '设定', dataType: 'text', maxConnections: 1 },
      { id: 'image_in', label: '参考图', dataType: 'image', maxConnections: 4 },
    ],
    outputs: [
      {
        id: 'char_out',
        label: '角色',
        dataType: 'character',
        maxConnections: 32,
      },
      {
        id: 'image_out',
        label: '定妆照',
        dataType: 'image',
        maxConnections: 32,
      },
      { id: 'audio_out', label: '音色', dataType: 'audio', maxConnections: 32 },
    ],
  },
  style: {
    title: '风格与特效',
    subtitle: '绑定风格 Skill、配色与 LoRA',
    mark: '风',
    inputs: [],
    outputs: [
      { id: 'style_out', label: '风格', dataType: 'style', maxConnections: 32 },
    ],
  },
  image_gen: {
    title: '图片生成',
    subtitle: '文生图、锁脸首帧与局部重绘',
    mark: '图',
    inputs: [
      { id: 'text_in', label: '提示词', dataType: 'text', maxConnections: 1 },
      {
        id: 'char_refs',
        label: '角色锚点',
        dataType: 'character',
        maxConnections: 8,
      },
      {
        id: 'image_refs',
        label: '参考图',
        dataType: 'image',
        maxConnections: 8,
      },
      { id: 'style_in', label: '风格', dataType: 'style', maxConnections: 4 },
      {
        id: 'pose3d_in',
        label: '3D参考',
        dataType: 'pose3d',
        maxConnections: 1,
      },
    ],
    outputs: [
      { id: 'image_out', label: '图片', dataType: 'image', maxConnections: 32 },
    ],
  },
  video_gen: {
    title: '视频导演',
    subtitle: '首尾帧、参考生视频与续拍',
    mark: '影',
    inputs: [
      { id: 'text_in', label: '提示词', dataType: 'text', maxConnections: 1 },
      {
        id: 'start_frame',
        label: '首帧',
        dataType: 'image',
        maxConnections: 1,
      },
      { id: 'end_frame', label: '尾帧', dataType: 'image', maxConnections: 1 },
      {
        id: 'char_refs',
        label: '角色锚点',
        dataType: 'character',
        maxConnections: 8,
      },
      {
        id: 'image_refs',
        label: '参考图',
        dataType: 'image',
        maxConnections: 8,
      },
      {
        id: 'video_in',
        label: '续拍视频',
        dataType: 'video',
        maxConnections: 1,
      },
      { id: 'audio_in', label: '音频', dataType: 'audio', maxConnections: 1 },
      { id: 'style_in', label: '风格', dataType: 'style', maxConnections: 4 },
      {
        id: 'pose3d_in',
        label: '3D运镜',
        dataType: 'pose3d',
        maxConnections: 1,
      },
    ],
    outputs: [
      { id: 'video_out', label: '视频', dataType: 'video', maxConnections: 32 },
    ],
  },
  audio_gen: {
    title: '音频配音',
    subtitle: '角色配音、声音克隆与配乐',
    mark: '声',
    inputs: [
      { id: 'text_in', label: '台词/词', dataType: 'text', maxConnections: 1 },
      {
        id: 'char_refs',
        label: '角色音色',
        dataType: 'character',
        maxConnections: 4,
      },
      { id: 'audio_in', label: '参考音', dataType: 'audio', maxConnections: 1 },
    ],
    outputs: [
      { id: 'audio_out', label: '音频', dataType: 'audio', maxConnections: 32 },
    ],
  },
  director_3d: {
    title: '3D 导演台',
    subtitle: '场景摆拍、人偶姿势与机位预演',
    mark: '3D',
    inputs: [
      {
        id: 'image_in',
        label: '全景/图',
        dataType: 'image',
        maxConnections: 4,
      },
      {
        id: 'char_refs',
        label: '角色',
        dataType: 'character',
        maxConnections: 8,
      },
    ],
    outputs: [
      {
        id: 'pose3d_out',
        label: '深度/线稿',
        dataType: 'pose3d',
        maxConnections: 32,
      },
      { id: 'image_out', label: '截图', dataType: 'image', maxConnections: 32 },
      { id: 'video_out', label: '预演', dataType: 'video', maxConnections: 32 },
    ],
  },
  group: {
    title: '节点编组',
    subtitle: '可复用工具箱子图容器',
    mark: '组',
    inputs: [
      { id: 'any_in', label: '输入', dataType: 'any', maxConnections: 8 },
    ],
    outputs: [
      { id: 'any_out', label: '输出', dataType: 'any', maxConnections: 32 },
    ],
  },
}

const text = z.string().max(250_000)
const required = text.min(1).refine((s) => s.trim().length > 0, '请填写内容')

export const storySchema = z.object({
  title: required,
  logline: required,
  content: required,
  characters: z.array(text),
})

export const shotSchema = z.object({
  id: required,
  title: required,
  description: required,
  duration: z.number().positive().max(600),
  characters: z.array(text),
  dialogue: text,
  camera: required,
  imagePrompt: required,
  videoPrompt: required,
})

export const storyboardSchema = z.object({
  shots: z
    .array(shotSchema)
    .min(1)
    .max(24)
    .refine(
      (shots) => new Set(shots.map((s) => s.id)).size === shots.length,
      '镜头 ID 不能重复',
    ),
})

const assetListSchema = z.object({
  assetIds: z.array(z.string().min(1).max(128)),
})

export const outputSchemas = {
  brief: z.object({ text: required }),
  story: storySchema,
  storyboard: storyboardSchema,
  prompt: z.object({ text: required, negativePrompt: text }),
  character: z.object({ characterId: required }).catchall(z.unknown()),
  style: z.record(z.string(), z.unknown()),
  image_gen: assetListSchema.catchall(z.unknown()),
  video_gen: assetListSchema.catchall(z.unknown()),
  audio_gen: assetListSchema.catchall(z.unknown()),
  director_3d: assetListSchema.catchall(z.unknown()),
  group: z.record(z.string(), z.unknown()),
}

export type Shot = z.infer<typeof shotSchema>

export const artifactSchema = z.object({
  id: z.string(),
  kind: z.enum(allNodeKinds),
  value: z.union([
    storySchema,
    storyboardSchema,
    outputSchemas.prompt,
    outputSchemas.brief,
    assetListSchema.catchall(z.unknown()),
    z.record(z.string(), z.unknown()),
  ]),
  createdAt: z.number(),
  source: z.enum(['model', 'manual']),
})
export type Artifact = z.infer<typeof artifactSchema>

export const nodeConfigSchema = z.object({
  text: z.string().max(32_000).default(''),
  providerId: z.string().max(128).default(''),
  instructions: z.string().max(12_000).default(''),
  temperature: z.number().min(0).max(2).default(0.7),
  shotCount: z.number().int().min(1).max(24).default(3),
  duration: z.number().int().min(1).max(600).default(15),
  templateId: z.string().max(128).optional(),
  characterId: z.string().max(128).optional(),
  characterStateId: z.string().max(128).optional(),
  skillIds: z.array(z.string().max(128)).max(16).optional(),
  extra: z.record(z.string(), z.unknown()).optional(),
})

export const workflowNodeSchema = z
  .object({
    id: z.string().min(1).max(128),
    kind: z.enum(allNodeKinds),
    label: z.string().max(200),
    position: z.object({ x: z.number(), y: z.number() }),
    config: nodeConfigSchema,
    output: artifactSchema.nullable(),
    stale: z.boolean(),
    parentId: z.string().max(128).optional(),
  })
  .superRefine((node, ctx) => {
    if (
      node.output &&
      (node.output.kind !== node.kind ||
        !outputSchemas[node.kind].safeParse(node.output.value).success)
    )
      ctx.addIssue({ code: 'custom', message: '节点输出类型无效' })
  })

export const workflowEdgeSchema = z.object({
  id: z.string().min(1).max(128),
  source: z.string().min(1).max(128),
  target: z.string().min(1).max(128),
  sourceHandle: z.string().max(64).optional(),
  targetHandle: z.string().max(64).optional(),
  dataType: z.enum(portDataTypes).optional(),
})

export const workflowSchema = z.object({
  schemaVersion: z.union([z.literal(1), z.literal(2)]),
  id: z.string().min(1).max(128),
  name: z.string().trim().min(1).max(300),
  nodes: z.array(workflowNodeSchema).min(1).max(200),
  edges: z.array(workflowEdgeSchema).max(600),
  viewport: z.object({
    x: z.number(),
    y: z.number(),
    zoom: z.number().min(0.1).max(4),
  }),
  updatedAt: z.number(),
})

export type Workflow = z.infer<typeof workflowSchema>
export type WorkflowNode = z.infer<typeof workflowNodeSchema>
export type WorkflowEdge = z.infer<typeof workflowEdgeSchema>

export interface AssetRecord {
  id: string
  projectId: string | null
  kind: 'image' | 'video' | 'audio' | 'pose3d' | 'subtitle'
  category: 'character' | 'scene' | 'prop' | 'vfx' | 'shot' | 'other'
  sha256: string
  relPath: string
  thumbRelPath: string | null
  mimeType: string
  byteSize: number
  width: number | null
  height: number | null
  durationMs: number | null
  rating: number
  isFavorite: boolean
  tags: string[]
  metadata: Record<string, unknown>
  createdAt: number
}

export function portTypesCompatible(
  source: PortDataType,
  target: PortDataType,
): boolean {
  return source === target || source === 'any' || target === 'any'
}

export function resolveEdgePorts(
  sourceKind: NodeKind,
  targetKind: NodeKind,
  sourceHandle?: string | null,
  targetHandle?: string | null,
): { sourcePort: PortSpec; targetPort: PortSpec } | null {
  const outs = nodeCatalog[sourceKind].outputs
  const ins = nodeCatalog[targetKind].inputs
  const isLegacyOut =
    !sourceHandle || sourceHandle === 'output' || sourceHandle === ''
  const isLegacyIn =
    !targetHandle || targetHandle === 'input' || targetHandle === ''

  const sourcePort = isLegacyOut
    ? outs[0]
    : outs.find((p) => p.id === sourceHandle)
  if (!sourcePort) return null

  const targetPort = isLegacyIn
    ? ins.find((p) => portTypesCompatible(sourcePort.dataType, p.dataType))
    : ins.find((p) => p.id === targetHandle)
  if (!targetPort) return null

  if (!portTypesCompatible(sourcePort.dataType, targetPort.dataType))
    return null
  return { sourcePort, targetPort }
}

export function validateWorkflowGraph(w: Workflow): string | null {
  const nodesById = new Map(w.nodes.map((n) => [n.id, n]))
  if (nodesById.size !== w.nodes.length) return '节点 ID 重复'
  if (new Set(w.edges.map((e) => e.id)).size !== w.edges.length)
    return '连线 ID 重复'

  const inDegrees = new Map(w.nodes.map((n) => [n.id, 0]))
  const portCounts = new Map<string, number>()
  const exactLinks = new Set<string>()

  for (const e of w.edges) {
    const source = nodesById.get(e.source)
    const target = nodesById.get(e.target)
    if (!source || !target || e.source === e.target) return '连线起点或终点无效'
    const resolved = resolveEdgePorts(
      source.kind,
      target.kind,
      e.sourceHandle,
      e.targetHandle,
    )
    if (!resolved) return '端口类型不兼容或端口不存在'
    const linkKey = `${e.source}:${resolved.sourcePort.id}->${e.target}:${resolved.targetPort.id}`
    if (exactLinks.has(linkKey)) return '同一对端口之间存在重复连线'
    exactLinks.add(linkKey)

    const portKey = `${e.target}:${resolved.targetPort.id}`
    const count = (portCounts.get(portKey) ?? 0) + 1
    if (count > resolved.targetPort.maxConnections)
      return `端口「${resolved.targetPort.label}」最多连接 ${resolved.targetPort.maxConnections} 个上游`
    portCounts.set(portKey, count)
    inDegrees.set(e.target, (inDegrees.get(e.target) ?? 0) + 1)
  }

  const queue = [...nodesById.keys()].filter((id) => inDegrees.get(id) === 0)
  let visited = 0
  while (queue.length) {
    const id = queue.shift()!
    visited++
    for (const edge of w.edges.filter((e) => e.source === id)) {
      const next = (inDegrees.get(edge.target) ?? 1) - 1
      inDegrees.set(edge.target, next)
      if (next === 0) queue.push(edge.target)
    }
  }
  return visited === nodesById.size ? null : '连接将产生循环'
}
