import { Handle, Position, type Node, type NodeProps } from '@xyflow/react'
import {
  catalog,
  outputSummary,
  statusLabels,
  type WorkflowNode,
} from './model'

export type CanvasNode = Node<
  { node: WorkflowNode; status?: string; providerName: string },
  'agent'
>
export function FlowNode({ data, selected }: NodeProps<CanvasNode>) {
  const { node, status, providerName } = data
  const spec = catalog[node.kind]
  return (
    <div
      className={`agent-node ${selected ? 'is-selected' : ''} ${status === 'running' ? 'is-running' : ''}`}
    >
      {spec.inputs.map((port, idx) => (
        <Handle
          key={port.id}
          type="target"
          position={Position.Left}
          id={port.id}
          title={`${port.label} (${port.dataType})`}
          style={
            spec.inputs.length > 1
              ? { top: `${((idx + 1) / (spec.inputs.length + 1)) * 100}%` }
              : undefined
          }
          aria-label={`${node.label}${port.label}输入`}
        />
      ))}
      <div className="agent-node-top">
        <span className="node-mark">{spec.mark}</span>
        <span className={`node-status ${status === 'failed' ? 'danger' : ''}`}>
          {status
            ? statusLabels[status]
            : node.stale
              ? '待更新'
              : node.output
                ? '已就绪'
                : '待配置'}
        </span>
      </div>
      <h3>{node.label || spec.title}</h3>
      <p className="node-subtitle">{spec.subtitle}</p>
      <div className="node-preview">{outputSummary(node)}</div>
      <div className="node-provider">
        <span className="status-dot" />
        {node.kind === 'brief'
          ? '手动输入 · 创作起点'
          : providerName || '尚未选择模型'}
      </div>
      {spec.outputs.map((port, idx) => (
        <Handle
          key={port.id}
          type="source"
          position={Position.Right}
          id={port.id}
          title={`${port.label} (${port.dataType})`}
          style={
            spec.outputs.length > 1
              ? { top: `${((idx + 1) / (spec.outputs.length + 1)) * 100}%` }
              : undefined
          }
          aria-label={`${node.label}${port.label}输出`}
        />
      ))}
    </div>
  )
}
