import { useEffect, useLayoutEffect, useRef } from 'react'
import { createPortal } from 'react-dom'
import './context-menu.css'

export interface ContextAction {
  label: string
  run: () => void
  disabled?: boolean
  danger?: boolean
}
export function ContextMenu({
  x,
  y,
  label,
  actions,
  onClose,
}: {
  x: number
  y: number
  label: string
  actions: ContextAction[]
  onClose: () => void
}) {
  const ref = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => {
    const item = ref.current!
    const rect = item.getBoundingClientRect()
    item.style.left = `${Math.max(8, Math.min(x, innerWidth - rect.width - 8))}px`
    item.style.top = `${Math.max(8, Math.min(y, innerHeight - rect.height - 8))}px`
    item
      .querySelector<HTMLButtonElement>('button:not(:disabled)')
      ?.focus({ preventScroll: true })
  }, [x, y])
  useEffect(() => {
    const close = (event: Event) => {
      if (
        !(event.target instanceof Node) ||
        !ref.current?.contains(event.target)
      )
        onClose()
    }
    document.addEventListener('pointerdown', close)
    window.addEventListener('scroll', close, true)
    window.addEventListener('resize', onClose)
    return () => {
      document.removeEventListener('pointerdown', close)
      window.removeEventListener('scroll', close, true)
      window.removeEventListener('resize', onClose)
    }
  }, [onClose])
  return createPortal(
    <div
      ref={ref}
      className="app-context-menu"
      role="menu"
      aria-label={label}
      onContextMenu={(e) => {
        e.preventDefault()
        e.stopPropagation()
      }}
      onKeyDown={(e) => {
        if (e.key === 'Escape' || e.key === 'Tab') {
          e.preventDefault()
          e.stopPropagation()
          onClose()
        }
        if (['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(e.key)) {
          e.preventDefault()
          const buttons = Array.from(
            ref.current!.querySelectorAll<HTMLButtonElement>(
              'button:not(:disabled)',
            ),
          )
          const index = buttons.indexOf(
            document.activeElement as HTMLButtonElement,
          )
          buttons[
            e.key === 'Home'
              ? 0
              : e.key === 'End'
                ? buttons.length - 1
                : (index + (e.key === 'ArrowDown' ? 1 : -1) + buttons.length) %
                  buttons.length
          ]?.focus()
        }
      }}
    >
      <p>{label}</p>
      {actions.map((action, i) => (
        <button
          key={`${action.label}-${i}`}
          role="menuitem"
          disabled={action.disabled}
          className={action.danger ? 'danger' : undefined}
          onClick={() => {
            onClose()
            action.run()
          }}
        >
          {action.label}
        </button>
      ))}
    </div>,
    document.querySelector('dialog[open]') ?? document.body,
  )
}
