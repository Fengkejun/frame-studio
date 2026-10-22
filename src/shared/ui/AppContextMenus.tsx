import { useEffect, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { isDesktop } from '../lib/desktop'
import { ContextMenu, type ContextAction } from './ContextMenu'

const pages = {
  agent: '灵感创作',
  workspace: '工作台',
  workflow: '高级画布',
  connections: '模型连接',
  settings: '设置',
} as const
export type AppPage = keyof typeof pages
export function AppContextMenus({
  onNavigate,
  onSidebar,
}: {
  onNavigate: (page: AppPage) => void
  onSidebar: () => void
}) {
  const [menu, setMenu] = useState<{
    x: number
    y: number
    actions: ContextAction[]
    target: HTMLElement
  } | null>(null)
  const [error, setError] = useState('')
  useEffect(() => {
    if (!isDesktop) return
    let disposed = false
    const unlisten = listen<string>('app-menu-navigate', ({ payload }) => {
      if (
        !disposed &&
        payload in pages &&
        !document.querySelector('dialog[open]')
      ) {
        setMenu(null)
        onNavigate(payload as AppPage)
      }
    })
    void unlisten.catch(() => {
      /* Navigation buttons remain available if the native listener is unavailable. */
    })
    return () => {
      disposed = true
      void unlisten.then((stop) => stop()).catch(() => {})
    }
  }, [onNavigate])
  useEffect(() => {
    function context(event: MouseEvent) {
      if (event.defaultPrevented || !(event.target instanceof HTMLElement))
        return
      event.preventDefault()
      setMenu(null)
      setError('')
      const target = event.target
      const field = target.closest(
        'input,textarea,[contenteditable="true"]',
      ) as HTMLInputElement | HTMLTextAreaElement | HTMLElement | null
      const input =
        field instanceof HTMLInputElement ||
        field instanceof HTMLTextAreaElement
          ? field
          : null
      const selected = input
        ? input.selectionStart !== input.selectionEnd
        : !!window.getSelection()?.toString()
      const editable = !!field && !(input?.disabled || input?.readOnly)
      const secret =
        input instanceof HTMLInputElement && input.type === 'password'
      if (isDesktop && (field || selected)) {
        field?.focus({ preventScroll: true })
        void invoke('show_edit_context_menu', { editable, secret }).catch((e) =>
          setError(String(e)),
        )
        return
      }
      const actions: ContextAction[] = []
      if (field || selected) {
        const start = input?.selectionStart,
          end = input?.selectionEnd
        const selection = window.getSelection()
        const range = selection?.rangeCount
          ? selection.getRangeAt(0).cloneRange()
          : null
        const restore = () => {
          field?.focus({ preventScroll: true })
          if (input && start != null && end != null)
            input.setSelectionRange(start, end)
          else if (range) {
            selection?.removeAllRanges()
            selection?.addRange(range)
          }
        }
        const edit = (command: string) => {
          restore()
          if (!document.execCommand(command))
            setError('此浏览器未允许该操作，请使用系统快捷键。')
        }
        if (editable)
          actions.push(
            { label: '撤销', run: () => edit('undo') },
            { label: '重做', run: () => edit('redo') },
          )
        if (!secret)
          actions.push({
            label: '复制',
            disabled: !selected,
            run: () => edit('copy'),
          })
        if (editable) {
          if (!secret)
            actions.push({
              label: '剪切',
              disabled: !selected,
              run: () => edit('cut'),
            })
          actions.push({
            label: '粘贴',
            run: () => {
              void navigator.clipboard
                .readText()
                .then((text) => {
                  restore()
                  if (!document.execCommand('insertText', false, text))
                    setError('无法粘贴，请使用系统快捷键。')
                })
                .catch(() => setError('无法读取剪贴板，请使用系统快捷键粘贴。'))
            },
          })
        }
        actions.push({
          label: '全选',
          disabled: !!input?.disabled,
          run: () => {
            restore()
            if (input) input.select()
            else document.execCommand('selectAll')
          },
        })
      } else {
        const media = target.closest('video,audio') as HTMLMediaElement | null
        if (media)
          actions.push(
            {
              label: media.paused ? '播放' : '暂停',
              run: () => {
                if (media.paused)
                  void media
                    .play()
                    .catch(() => setError('无法播放，请检查媒体文件。'))
                else media.pause()
              },
            },
            {
              label: media.muted ? '开启声音' : '静音',
              run: () => {
                media.muted = !media.muted
              },
            },
            {
              label: '从头播放',
              run: () => {
                media.currentTime = 0
                void media
                  .play()
                  .catch(() => setError('无法播放，请检查媒体文件。'))
              },
            },
            {
              label: '恢复正常速度',
              run: () => {
                media.playbackRate = 1
              },
            },
          )
        if (!target.closest('dialog')) {
          for (const [page, label] of Object.entries(pages))
            actions.push({
              label: `打开${label}`,
              run: () => onNavigate(page as AppPage),
            })
          actions.push({ label: '展开／收起侧栏', run: onSidebar })
        }
        if (!actions.length) actions.push({ label: '关闭菜单', run: () => {} })
      }
      setMenu({ x: event.clientX, y: event.clientY, actions, target })
    }
    function keyboard(event: KeyboardEvent) {
      if (
        !event.defaultPrevented &&
        (event.key === 'ContextMenu' ||
          (event.shiftKey && event.key === 'F10')) &&
        event.target instanceof HTMLElement
      ) {
        event.preventDefault()
        const rect = event.target.getBoundingClientRect()
        event.target.dispatchEvent(
          new MouseEvent('contextmenu', {
            bubbles: true,
            cancelable: true,
            clientX: rect.left + 16,
            clientY: rect.bottom,
          }),
        )
      }
    }
    document.addEventListener('contextmenu', context)
    document.addEventListener('keydown', keyboard)
    return () => {
      document.removeEventListener('contextmenu', context)
      document.removeEventListener('keydown', keyboard)
    }
  }, [onNavigate, onSidebar])
  return (
    <>
      {menu && (
        <ContextMenu
          {...menu}
          label="快捷操作"
          onClose={() => {
            menu.target.focus({ preventScroll: true })
            setMenu(null)
          }}
        />
      )}
      {error && (
        <div className="app-menu-error" role="alert">
          {error}
          <button onClick={() => setError('')}>关闭</button>
        </div>
      )}
    </>
  )
}
