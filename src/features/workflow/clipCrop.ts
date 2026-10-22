import type { FrameCrop } from './mediaApi'

export type { FrameCrop }
export const MIN_CROP = 500
export const FULL_CROP: FrameCrop = { x: 0, y: 0, w: 10000, h: 10000 }

function clamp(value: number, min: number, max: number) {
  return Math.min(max, Math.max(min, value))
}

export function isFullCrop(crop: FrameCrop | undefined) {
  return (
    !crop ||
    (crop.x === 0 && crop.y === 0 && crop.w === 10000 && crop.h === 10000)
  )
}

export function cropError(crop: FrameCrop | undefined) {
  if (!crop) return ''
  const { x, y, w, h } = crop
  if (![x, y, w, h].every((value) => Number.isInteger(value)))
    return '画面取景坐标无效'
  if (
    w < MIN_CROP ||
    h < MIN_CROP ||
    x < 0 ||
    y < 0 ||
    x + w > 10000 ||
    y + h > 10000
  )
    return '画面取景须留在原画面内，宽高至少为原画面的 5%。'
  return ''
}

export function normalizeCrop(crop: FrameCrop): FrameCrop {
  const w = clamp(Math.round(crop.w), MIN_CROP, 10000)
  const h = clamp(Math.round(crop.h), MIN_CROP, 10000)
  return {
    x: clamp(Math.round(crop.x), 0, 10000 - w),
    y: clamp(Math.round(crop.y), 0, 10000 - h),
    w,
    h,
  }
}

export function centeredCrop(
  sourceWidth: number,
  sourceHeight: number,
  aspect: number,
): FrameCrop {
  if (
    sourceWidth <= 0 ||
    sourceHeight <= 0 ||
    !Number.isFinite(aspect) ||
    aspect <= 0
  )
    return FULL_CROP
  const sourceAspect = sourceWidth / sourceHeight
  const w =
    sourceAspect > aspect ? Math.round((aspect / sourceAspect) * 10000) : 10000
  const h =
    sourceAspect > aspect ? 10000 : Math.round((sourceAspect / aspect) * 10000)
  return normalizeCrop({
    x: (10000 - w) / 2,
    y: (10000 - h) / 2,
    w,
    h,
  })
}

export function moveCrop(crop: FrameCrop, dx: number, dy: number) {
  return normalizeCrop({ ...crop, x: crop.x + dx, y: crop.y + dy })
}

export function scaleCrop(crop: FrameCrop, factor: number) {
  if (!Number.isFinite(factor) || factor <= 0) return normalizeCrop(crop)
  const width = crop.w * factor
  const height = crop.h * factor
  return normalizeCrop({
    x: crop.x + crop.w / 2 - width / 2,
    y: crop.y + crop.h / 2 - height / 2,
    w: width,
    h: height,
  })
}

export type CropEdge = 'n' | 's' | 'e' | 'w' | 'nw' | 'ne' | 'sw' | 'se'

export function resizeCrop(
  origin: FrameCrop,
  edge: CropEdge,
  dx: number,
  dy: number,
) {
  let { x, y, w, h } = origin
  const right = x + w
  const bottom = y + h
  if (edge.includes('w')) {
    x = clamp(x + dx, 0, right - MIN_CROP)
    w = right - x
  }
  if (edge.includes('e')) w = clamp(w + dx, MIN_CROP, 10000 - x)
  if (edge.includes('n')) {
    y = clamp(y + dy, 0, bottom - MIN_CROP)
    h = bottom - y
  }
  if (edge.includes('s')) h = clamp(h + dy, MIN_CROP, 10000 - y)
  return normalizeCrop({ x, y, w, h })
}

export function cropPixelAspect(
  crop: FrameCrop,
  sourceWidth: number,
  sourceHeight: number,
) {
  const width = sourceWidth > 0 ? sourceWidth : 10000
  const height = sourceHeight > 0 ? sourceHeight : 10000
  return (crop.w * width) / (crop.h * height)
}

export function fittedSize(
  containerAspect: number,
  contentAspect: number,
  mode: 'contain' | 'cover',
) {
  if (
    !Number.isFinite(containerAspect) ||
    !Number.isFinite(contentAspect) ||
    containerAspect <= 0 ||
    contentAspect <= 0
  )
    return { width: 100, height: 100 }
  const wider = contentAspect > containerAspect
  if (mode === 'contain')
    return wider
      ? { width: 100, height: (containerAspect / contentAspect) * 100 }
      : { width: (contentAspect / containerAspect) * 100, height: 100 }
  return wider
    ? { width: (contentAspect / containerAspect) * 100, height: 100 }
    : { width: 100, height: (containerAspect / contentAspect) * 100 }
}

export function clampTrim(
  startMs: number,
  endMs: number,
  durationMs: number,
): [number, number] {
  const max = Math.max(100, Math.round(durationMs))
  let start = Math.max(0, Math.min(Math.round(startMs), max - 100))
  let end = Math.max(100, Math.min(Math.round(endMs), max))
  if (end - start < 100) {
    if (start + 100 <= max) end = start + 100
    else start = Math.max(0, end - 100)
  }
  if (end - start > 60_000) {
    if (start < end - 60_000) start = end - 60_000
    if (end > start + 60_000) end = start + 60_000
  }
  return [start, end]
}
