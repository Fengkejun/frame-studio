import contract from '@/shared/production-contract.json'
import { storyboardSchema, type Shot } from './model'

export const productionContract = contract
export type ProductionOutput =
  'native-video' | 'image-narrative' | 'script-only'

export function validatePlannedStoryboard(
  shots: Shot[],
  count: number,
  duration: number,
): string | null {
  if (
    !Number.isInteger(count) ||
    count < 1 ||
    count > contract.maxShots ||
    !Number.isFinite(duration) ||
    duration < 1 ||
    duration > contract.maxDurationSeconds
  )
    return '计划镜头数或目标时长超出制作范围'
  if (!storyboardSchema.safeParse({ shots }).success)
    return '分镜结构、镜头 ID 或时长无效'
  if (shots.length !== count) return '分镜数量与制作计划不一致'
  const total = shots.reduce((sum, shot) => sum + shot.duration, 0)
  return Math.abs(total - duration) > contract.durationToleranceSeconds
    ? '分镜总时长与制作计划不一致'
    : null
}
