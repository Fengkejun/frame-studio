import { test, expect } from '@playwright/test'
import {
  validatePlannedStoryboard,
  productionContract,
} from '../src/features/workflow/productionContract'
import type { Shot } from '../src/features/workflow/model'

const board = (durations: number[]): Shot[] =>
  durations.map((duration, i) => ({
    id: `shot-${i}`,
    title: '镜头',
    description: '动作',
    duration,
    characters: [],
    dialogue: '',
    camera: '推进',
    imagePrompt: '首帧',
    videoPrompt: '动作',
  }))

test('production bounds, count, IDs and timing use the shared native contract', () => {
  expect(productionContract.schemaVersion).toBe(1)
  expect(productionContract.outputTypes).toEqual([
    'native-video',
    'image-narrative',
    'script-only',
  ])
  expect(validatePlannedStoryboard(board([4, 4, 4]), 3, 12)).toBeNull()
  expect(validatePlannedStoryboard(board([1]), 1, 1)).toBeNull()
  expect(
    validatePlannedStoryboard(board(Array(24).fill(25)), 24, 600),
  ).toBeNull()
  expect(validatePlannedStoryboard(board([4, 4, 4]), 2, 12)).toContain('数量')
  expect(validatePlannedStoryboard(board([4, 4, 4]), 3, 13)).toContain('总时长')
  expect(validatePlannedStoryboard(board([4]), 25, 4)).toContain('范围')
  expect(validatePlannedStoryboard(board([4]), 1, NaN)).toContain('范围')
  const duplicate = board([4, 4, 4])
  duplicate[1].id = duplicate[0].id
  expect(validatePlannedStoryboard(duplicate, 3, 12)).toContain('ID')
})
