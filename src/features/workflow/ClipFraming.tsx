import {
  useEffect,
  useRef,
  useState,
  type PointerEvent,
  type KeyboardEvent,
  type RefObject,
} from 'react'
import { isDesktop } from '@/shared/lib/desktop'
import { imagePreview, videoPreview } from './mediaApi'
import {
  FULL_CROP,
  centeredCrop,
  clampTrim,
  cropPixelAspect,
  fittedSize,
  moveCrop,
  normalizeCrop,
  resizeCrop,
  scaleCrop,
  type CropEdge,
  type FrameCrop,
} from './clipCrop'

const HANDLES: CropEdge[] = ['nw', 'n', 'ne', 'e', 'se', 's', 'sw', 'w']

function percent(value: number) {
  return (value / 100).toFixed(1)
}

export function ClipTrimBar({
  durationMs,
  startMs,
  endMs,
  onChange,
}: {
  durationMs: number
  startMs: number
  endMs: number
  onChange: (startMs: number, endMs: number) => void
}) {
  const track = useRef<HTMLDivElement>(null)
  const drag = useRef<{
    kind: 'start' | 'end' | 'move'
    start: number
    end: number
    x: number
  } | null>(null)
  const max = Math.max(durationMs, endMs, 1000)

  function begin(kind: 'start' | 'end' | 'move', event: PointerEvent) {
    event.preventDefault()
    event.stopPropagation()
    track.current?.setPointerCapture(event.pointerId)
    drag.current = { kind, start: startMs, end: endMs, x: event.clientX }
  }
  function move(event: PointerEvent) {
    const current = drag.current
    const rect = track.current?.getBoundingClientRect()
    if (!current || !rect || rect.width <= 0) return
    const delta = ((event.clientX - current.x) / rect.width) * max
    if (current.kind === 'start')
      onChange(...clampTrim(current.start + delta, current.end, max))
    else if (current.kind === 'end')
      onChange(...clampTrim(current.start, current.end + delta, max))
    else {
      const length = current.end - current.start
      const start = Math.max(0, Math.min(current.start + delta, max - length))
      onChange(Math.round(start), Math.round(start + length))
    }
  }

  const left = (startMs / max) * 100
  const width = Math.max(0, ((endMs - startMs) / max) * 100)
  return (
    <div className="clip-trim-wrap">
      <div className="clip-trim-label">
        <span>入点 {(startMs / 1000).toFixed(2)} 秒</span>
        <span>出点 {(endMs / 1000).toFixed(2)} 秒</span>
        <span>素材 {(max / 1000).toFixed(2)} 秒</span>
      </div>
      <div
        ref={track}
        className="clip-trim"
        onPointerMove={move}
        onPointerUp={() => {
          drag.current = null
        }}
        onPointerCancel={() => {
          drag.current = null
        }}
      >
        <div
          className="clip-trim-range"
          style={{ left: `${left}%`, width: `${width}%` }}
          onPointerDown={(event) => begin('move', event)}
        >
          <span
            className="clip-trim-handle start"
            aria-hidden="true"
            onPointerDown={(event) => begin('start', event)}
          />
          <span
            className="clip-trim-handle end"
            aria-hidden="true"
            onPointerDown={(event) => begin('end', event)}
          />
        </div>
      </div>
    </div>
  )
}

function CroppedMedia({
  videoUrl,
  imageUrl,
  crop,
  videoRef,
  onTime,
}: {
  videoUrl: string
  imageUrl: string
  crop: FrameCrop
  videoRef?: RefObject<HTMLVideoElement | null>
  onTime?: () => void
}) {
  const style = {
    width: `${(10000 / crop.w) * 100}%`,
    height: `${(10000 / crop.h) * 100}%`,
    left: `${(-crop.x / crop.w) * 100}%`,
    top: `${(-crop.y / crop.h) * 100}%`,
  }
  if (videoUrl)
    return (
      <video
        ref={videoRef}
        src={videoUrl}
        style={style}
        muted
        playsInline
        preload="auto"
        onTimeUpdate={onTime}
      />
    )
  if (imageUrl)
    return <img src={imageUrl} alt="" draggable={false} style={style} />
  return null
}

export function ClipCropEditor({
  imageVersionId,
  videoVersionId,
  sourceWidth,
  sourceHeight,
  exportAspect,
  fit,
  caption,
  trimStartMs,
  trimEndMs,
  crop,
  onChange,
}: {
  imageVersionId?: string
  videoVersionId: string
  sourceWidth: number
  sourceHeight: number
  exportAspect: '9:16' | '16:9' | '1:1'
  fit: 'contain' | 'cover' | 'blur'
  caption: string
  trimStartMs: number
  trimEndMs: number
  crop: FrameCrop | undefined
  onChange: (crop: FrameCrop) => void
}) {
  const stage = useRef<HTMLDivElement>(null)
  const stageVideo = useRef<HTMLVideoElement>(null)
  const resultVideo = useRef<HTMLVideoElement>(null)
  const drag = useRef<{
    kind: 'move' | CropEdge
    origin: FrameCrop
    x: number
    y: number
    width: number
    height: number
  } | null>(null)
  const [url, setUrl] = useState('')
  const [videoUrl, setVideoUrl] = useState('')
  const [playing, setPlaying] = useState(false)
  const [note, setNote] = useState('')
  const frame = normalizeCrop(crop ?? FULL_CROP)
  const exportRatio =
    exportAspect === '9:16' ? 9 / 16 : exportAspect === '1:1' ? 1 : 16 / 9
  const contentRatio = cropPixelAspect(frame, sourceWidth, sourceHeight)
  const fitted = fittedSize(
    exportRatio,
    contentRatio,
    fit === 'cover' ? 'cover' : 'contain',
  )
  const covered = fittedSize(exportRatio, contentRatio, 'cover')

  useEffect(() => {
    if (!imageVersionId) return
    let alive = true
    imagePreview(imageVersionId)
      .then((value) => {
        if (alive) setUrl(value)
      })
      .catch(() => {
        if (alive) setUrl('')
      })
    return () => {
      alive = false
    }
  }, [imageVersionId])
  useEffect(() => {
    if (!isDesktop) return
    let alive = true
    videoPreview(videoVersionId)
      .then((value) => {
        if (alive) setVideoUrl(value)
      })
      .catch(() => {
        if (alive) setVideoUrl('')
      })
    return () => {
      alive = false
    }
  }, [videoVersionId])
  useEffect(() => {
    const time = trimStartMs / 1000
    for (const video of [stageVideo.current, resultVideo.current]) {
      if (video && Math.abs(video.currentTime - time) > 0.05)
        video.currentTime = time
    }
  }, [trimStartMs, videoUrl])

  function applyAspect(aspect: number) {
    if (sourceWidth <= 0 || sourceHeight <= 0) {
      setNote('还不知道素材宽高，请等视频信息读取完成后再按画幅取景。')
      return
    }
    setNote('')
    onChange(centeredCrop(sourceWidth, sourceHeight, aspect))
  }
  function begin(kind: 'move' | CropEdge, event: PointerEvent) {
    const rect = stage.current?.getBoundingClientRect()
    if (!rect || rect.width <= 0 || rect.height <= 0) return
    event.preventDefault()
    event.stopPropagation()
    stage.current?.setPointerCapture(event.pointerId)
    drag.current = {
      kind,
      origin: frame,
      x: event.clientX,
      y: event.clientY,
      width: rect.width,
      height: rect.height,
    }
  }
  function move(event: PointerEvent) {
    const current = drag.current
    if (!current) return
    const dx = ((event.clientX - current.x) / current.width) * 10000
    const dy = ((event.clientY - current.y) / current.height) * 10000
    onChange(
      current.kind === 'move'
        ? moveCrop(current.origin, dx, dy)
        : resizeCrop(current.origin, current.kind, dx, dy),
    )
  }
  function followTrim() {
    const video = stageVideo.current
    const preview = resultVideo.current
    if (!video) return
    if (video.currentTime * 1000 >= trimEndMs - 40) {
      const start = trimStartMs / 1000
      video.currentTime = start
      if (preview) preview.currentTime = start
      return
    }
    if (preview && Math.abs(preview.currentTime - video.currentTime) > 0.12)
      preview.currentTime = video.currentTime
  }
  async function togglePlay() {
    const video = stageVideo.current
    if (!video) return
    if (!video.paused) {
      video.pause()
      resultVideo.current?.pause()
      setPlaying(false)
      return
    }
    const ms = video.currentTime * 1000
    if (ms < trimStartMs || ms >= trimEndMs - 40)
      video.currentTime = trimStartMs / 1000
    if (resultVideo.current) resultVideo.current.currentTime = video.currentTime
    try {
      await video.play()
      await resultVideo.current?.play()
      setPlaying(true)
    } catch {
      setPlaying(false)
      setNote('无法播放这段视频，请确认桌面应用能打开原片。')
    }
  }

  const hasPicture = Boolean(videoUrl || url)
  return (
    <div className="clip-crop">
      <p className="field-hint">
        拖动取景框移动，拖动边缘改变范围。右侧是导出画幅里的取景和片段字幕示意；播放只在入点和出点之间循环。
      </p>
      <div className="clip-crop-presets">
        <button className="small-button" onClick={() => onChange(FULL_CROP)}>
          完整画面
        </button>
        <button className="small-button" onClick={() => applyAspect(9 / 16)}>
          9:16
        </button>
        <button className="small-button" onClick={() => applyAspect(16 / 9)}>
          16:9
        </button>
        <button className="small-button" onClick={() => applyAspect(1)}>
          1:1
        </button>
        <button
          className="small-button"
          onClick={() => applyAspect(exportRatio)}
        >
          对齐导出画幅
        </button>
        <button
          className="small-button"
          disabled={!videoUrl}
          onClick={() => void togglePlay()}
        >
          {playing ? '暂停片段' : '从入点播放'}
        </button>
      </div>
      <label className="field-label">
        画面缩放
        <input
          type="range"
          min={5}
          max={100}
          step={1}
          aria-label="画面缩放"
          value={Math.round(Math.max(frame.w, frame.h) / 100)}
          onChange={(event) => {
            const next = Number(event.target.value) / 100
            const current = Math.max(frame.w, frame.h) / 10000
            if (current > 0) onChange(scaleCrop(frame, next / current))
          }}
        />
      </label>
      <div className="clip-crop-work">
        <div
          ref={stage}
          className={
            hasPicture ? 'clip-crop-stage' : 'clip-crop-stage is-empty'
          }
          style={
            videoUrl || !url
              ? {
                  aspectRatio:
                    sourceWidth > 0 && sourceHeight > 0
                      ? `${sourceWidth} / ${sourceHeight}`
                      : '16 / 9',
                }
              : undefined
          }
          onPointerMove={move}
          onPointerUp={() => {
            drag.current = null
          }}
          onPointerCancel={() => {
            drag.current = null
          }}
        >
          {videoUrl ? (
            <video
              ref={stageVideo}
              src={videoUrl}
              muted
              playsInline
              preload="auto"
              onTimeUpdate={followTrim}
              onPause={() => setPlaying(false)}
              onPlay={() => setPlaying(true)}
            />
          ) : (
            url && <img src={url} alt="" draggable={false} />
          )}
          <div
            className="clip-crop-box"
            role="application"
            tabIndex={0}
            aria-label="画面取景框，拖动移动，方向键微调"
            style={{
              left: `${frame.x / 100}%`,
              top: `${frame.y / 100}%`,
              width: `${frame.w / 100}%`,
              height: `${frame.h / 100}%`,
            }}
            onPointerDown={(event) => begin('move', event)}
            onKeyDown={(event: KeyboardEvent) => {
              const step = event.shiftKey ? 500 : 100
              let dx = 0
              let dy = 0
              if (event.key === 'ArrowLeft') dx = -step
              else if (event.key === 'ArrowRight') dx = step
              else if (event.key === 'ArrowUp') dy = -step
              else if (event.key === 'ArrowDown') dy = step
              else return
              event.preventDefault()
              onChange(moveCrop(frame, dx, dy))
            }}
          >
            <span className="clip-crop-grid" />
            {HANDLES.map((edge) => (
              <span
                key={edge}
                className={`clip-crop-handle ${edge}`}
                aria-hidden="true"
                onPointerDown={(event) => begin(edge, event)}
              />
            ))}
          </div>
        </div>
        <div className="clip-result-column">
          <span>成片取景</span>
          <div
            className="clip-result"
            style={{ aspectRatio: exportAspect.replace(':', ' / ') }}
          >
            {fit === 'blur' && (
              <div
                className="clip-result-window is-blur"
                style={{
                  width: `${covered.width}%`,
                  height: `${covered.height}%`,
                }}
              >
                <CroppedMedia
                  videoUrl={url ? '' : videoUrl}
                  imageUrl={url}
                  crop={frame}
                />
              </div>
            )}
            <div
              className="clip-result-window"
              style={{ width: `${fitted.width}%`, height: `${fitted.height}%` }}
            >
              <CroppedMedia
                videoUrl={videoUrl}
                imageUrl={url}
                crop={frame}
                videoRef={resultVideo}
              />
            </div>
            {caption.trim() && (
              <span className="clip-result-caption">{caption}</span>
            )}
          </div>
        </div>
      </div>
      <p className="field-hint">
        左 {percent(frame.x)}% · 上 {percent(frame.y)}% · 宽 {percent(frame.w)}%
        · 高 {percent(frame.h)}%
        {!hasPicture && ' · 没有预览时仍可按比例裁切整段视频。'}
        {videoUrl ? ' 播放到出点后回到入点。' : ' 桌面应用可播放裁剪区间。'}
      </p>
      {note && <p className="workflow-error">{note}</p>}
    </div>
  )
}
