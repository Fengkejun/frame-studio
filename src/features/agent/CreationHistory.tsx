import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { errorMessage } from '../workflow/api'
import * as api from './api'

const viewLabels: Record<api.HistoryView, string> = {
  active: '创作历史',
  archived: '已归档',
  deleted: '最近删除',
}

export function CreationHistory({
  sessions,
  selected,
  view,
  disabled,
  onView,
  onSelect,
  onNew,
  onUpdate,
  onBatch,
}: {
  sessions: api.Session[]
  selected: string
  view: api.HistoryView
  disabled: boolean
  onView: (view: api.HistoryView) => void
  onSelect: (id: string) => void
  onNew: () => void
  onUpdate: (
    session: api.Session,
    action: api.HistoryAction,
    title?: string,
  ) => Promise<void>
  onBatch: (ids: string[], action: 'restore' | 'purge') => Promise<void>
}) {
  const [query, setQuery] = useState('')
  const [menu, setMenu] = useState<{ id: string; x: number; y: number } | null>(
    null,
  )
  const [dialog, setDialog] = useState<{
    session: api.Session
    action: 'rename' | 'trash' | 'purge'
  } | null>(null)
  const [pending, setPending] = useState(false)
  const [batchDialog, setBatchDialog] = useState<{
    ids: string[]
    action: 'restore' | 'purge'
  } | null>(null)
  const [error, setError] = useState('')
  const locked = disabled || pending
  const menuSession = menu ? sessions.find((s) => s.id === menu.id) : undefined
  const needle = query.trim().toLocaleLowerCase()
  const visible = sessions
    .filter(
      (s) =>
        api.historyView(s) === view &&
        `${api.sessionTitle(s)} ${s.request.goal} ${s.plan?.title ?? ''}`
          .toLocaleLowerCase()
          .includes(needle),
    )
    .sort(
      (a, b) =>
        Number(!!b.history?.pinned) - Number(!!a.history?.pinned) ||
        b.createdAt - a.createdAt ||
        b.id.localeCompare(a.id),
    )
  async function update(
    session: api.Session,
    action: api.HistoryAction,
    title?: string,
  ) {
    if (locked) return
    setPending(true)
    setError('')
    try {
      await onUpdate(session, action, title)
      setDialog(null)
      setMenu(null)
    } catch (e) {
      setError(errorMessage(e))
    } finally {
      setPending(false)
    }
  }
  return (
    <aside className="agent-history" aria-label="创作会话">
      <div className="agent-history-title">
        <span>灵感与作品</span>
        <button
          className="small-button"
          disabled={pending}
          onClick={() => {
            setQuery('')
            setMenu(null)
            onNew()
          }}
          aria-label="新建 Agent 创作"
        >
          ＋
        </button>
      </div>
      <div className="agent-history-views" role="group" aria-label="历史分类">
        {(Object.keys(viewLabels) as api.HistoryView[]).map((key) => (
          <button
            key={key}
            aria-pressed={view === key}
            disabled={pending}
            onClick={() => {
              setMenu(null)
              setError('')
              onView(key)
            }}
          >
            {viewLabels[key]}
            <span>
              {sessions.filter((s) => api.historyView(s) === key).length}
            </span>
          </button>
        ))}
      </div>
      <input
        className="agent-history-search"
        type="search"
        aria-label="搜索创作历史"
        placeholder="搜索名称或创作需求"
        value={query}
        onChange={(e) => setQuery(e.target.value)}
      />
      <p className="agent-history-hint">右键点击记录可重命名、归档或删除。</p>
      {error && !dialog && !batchDialog && (
        <p className="agent-error" role="alert">
          {error}
        </p>
      )}
      {view === 'deleted' && (
        <>
          <p className="agent-history-hint">
            右键可恢复或彻底删除记录。关联项目与媒体文件保留。
          </p>
          <div
            className="agent-history-batch"
            role="group"
            aria-label="最近删除批量操作"
          >
            {(['restore', 'purge'] as const).map((action) => (
              <button
                key={action}
                className="small-button"
                disabled={
                  locked ||
                  !sessions.some((s) => api.historyView(s) === 'deleted') ||
                  (action === 'purge' && sessions.some(api.running))
                }
                onClick={() => {
                  setMenu(null)
                  setError('')
                  setBatchDialog({
                    action,
                    ids: sessions
                      .filter((s) => api.historyView(s) === 'deleted')
                      .map((s) => s.id),
                  })
                }}
              >
                {action === 'restore' ? '一键恢复' : '清空最近删除…'}
              </button>
            ))}
          </div>
        </>
      )}
      {!visible.length && (
        <p className="agent-history-empty">
          {needle
            ? '没有匹配的创作记录。'
            : view === 'archived'
              ? '暂无已归档的创作。'
              : view === 'deleted'
                ? '最近删除为空。'
                : '每一次灵感，都在这里继续。'}
        </p>
      )}
      {visible.map((s) => (
        <div
          key={s.id}
          className={`agent-history-row ${selected === s.id ? 'selected' : ''}`}
        >
          <div className="agent-history-row-head">
            <button
              id={`history-item-${s.id}`}
              className="agent-history-item"
              disabled={pending}
              aria-current={selected === s.id ? 'true' : undefined}
              aria-haspopup="menu"
              aria-expanded={menu?.id === s.id}
              onContextMenu={(e) => {
                e.preventDefault()
                if (!locked) {
                  setMenu({ id: s.id, x: e.clientX, y: e.clientY })
                  setError('')
                }
              }}
              onKeyDown={(e) => {
                if (
                  e.key === 'ContextMenu' ||
                  (e.shiftKey && e.key === 'F10')
                ) {
                  e.preventDefault()
                  if (!locked) {
                    const bounds = e.currentTarget.getBoundingClientRect()
                    setMenu({ id: s.id, x: bounds.left + 16, y: bounds.bottom })
                    setError('')
                  }
                }
              }}
              onClick={() => {
                setMenu(null)
                onSelect(s.id)
              }}
            >
              <strong title={api.sessionTitle(s)}>
                {s.history?.pinned && (
                  <span className="agent-history-pin">置顶 · </span>
                )}
                {api.sessionTitle(s)}
              </strong>
              <small>
                <span className={api.running(s) ? 'agent-live-dot' : ''} />
                {api.statusNames[s.status] ?? s.status} ·{' '}
                {new Date(s.createdAt).toLocaleDateString('zh-CN')}
              </small>
            </button>
          </div>
        </div>
      ))}
      {menu && menuSession && (
        <HistoryContextMenu
          session={menuSession}
          x={menu.x}
          y={menu.y}
          disabled={locked}
          agentRunning={sessions.some(api.running)}
          onClose={(focus) => {
            if (focus)
              document.getElementById(`history-item-${menu.id}`)?.focus()
            setMenu(null)
          }}
          onAction={(operation) => {
            setMenu(null)
            if (
              operation === 'rename' ||
              operation === 'trash' ||
              operation === 'purge'
            ) {
              setDialog({ session: menuSession, action: operation })
              setError('')
            } else void update(menuSession, operation)
          }}
        />
      )}
      <div className="agent-history-foot">
        项目与媒体保存在本机
        <br />
        模型密钥存入系统凭据库
      </div>
      {dialog && (
        <HistoryDialog
          key={`${dialog.session.id}-${dialog.action}`}
          {...dialog}
          pending={locked}
          error={error}
          onClose={() => {
            if (!pending) {
              setDialog(null)
              setError('')
            }
          }}
          onSave={(title) => void update(dialog.session, dialog.action, title)}
        />
      )}
      {batchDialog && (
        <BatchHistoryDialog
          action={batchDialog.action}
          count={batchDialog.ids.length}
          pending={locked}
          error={error}
          onClose={() => {
            if (!pending) {
              setBatchDialog(null)
              setError('')
            }
          }}
          onSave={async () => {
            if (locked) return
            setPending(true)
            setError('')
            try {
              await onBatch(batchDialog.ids, batchDialog.action)
              setBatchDialog(null)
            } catch (e) {
              setError(errorMessage(e))
            } finally {
              setPending(false)
            }
          }}
        />
      )}
    </aside>
  )
}

function BatchHistoryDialog({
  action,
  count,
  pending,
  error,
  onClose,
  onSave,
}: {
  action: 'restore' | 'purge'
  count: number
  pending: boolean
  error: string
  onClose: () => void
  onSave: () => Promise<void>
}) {
  const ref = useRef<HTMLDialogElement>(null)
  const [confirmed, setConfirmed] = useState(false)
  const purging = action === 'purge'
  useEffect(() => {
    const dialog = ref.current!
    dialog.showModal()
    return () => dialog.close()
  }, [])
  return (
    <dialog
      ref={ref}
      className="agent-dialog agent-history-dialog"
      aria-label={purging ? '清空最近删除' : '恢复全部记录'}
      onCancel={(e) => {
        e.preventDefault()
        if (!pending) onClose()
      }}
    >
      <form
        onSubmit={(e) => {
          e.preventDefault()
          if (!pending && (!purging || confirmed)) void onSave()
        }}
      >
        <header>
          <h2>{purging ? '清空最近删除？' : '恢复全部记录？'}</h2>
        </header>
        <p>
          本次将{purging ? '彻底删除' : '恢复'}“最近删除”中的全部 {count}{' '}
          条记录，包括搜索筛选后未显示的记录。
        </p>
        <p>
          {purging
            ? '创作记录无法恢复。关联项目、剧本、分镜、媒体文件和云端任务保留。'
            : '记录将恢复到原来的创作历史或已归档分类，保留名称和置顶状态。'}
        </p>
        {purging && (
          <label className="agent-history-confirm">
            <input
              type="checkbox"
              checked={confirmed}
              disabled={pending}
              onChange={(e) => setConfirmed(e.target.checked)}
            />
            我确认彻底删除以上全部记录，且无法恢复
          </label>
        )}
        {error && (
          <p className="agent-error" role="alert">
            {error}
          </p>
        )}
        <footer>
          <button
            type="button"
            className="small-button"
            disabled={pending}
            onClick={onClose}
          >
            取消
          </button>
          <button
            className={`button ${purging ? 'agent-history-delete' : 'primary'}`}
            disabled={pending || (purging && !confirmed)}
          >
            {pending
              ? '正在处理…'
              : purging
                ? `彻底删除 ${count} 条记录`
                : `恢复 ${count} 条记录`}
          </button>
        </footer>
      </form>
    </dialog>
  )
}

function HistoryContextMenu({
  session,
  x,
  y,
  disabled,
  agentRunning,
  onClose,
  onAction,
}: {
  session: api.Session
  x: number
  y: number
  disabled: boolean
  agentRunning: boolean
  onClose: (focus: boolean) => void
  onAction: (action: api.HistoryAction) => void
}) {
  const ref = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => {
    const menu = ref.current!
    const bounds = menu.getBoundingClientRect()
    menu.style.left = `${Math.max(8, Math.min(x, window.innerWidth - bounds.width - 8))}px`
    menu.style.top = `${Math.max(8, Math.min(y, window.innerHeight - bounds.height - 8))}px`
    menu
      .querySelector<HTMLButtonElement>('button:not(:disabled)')
      ?.focus({ preventScroll: true })
  }, [x, y, session.id])
  useEffect(() => {
    function outside(e: PointerEvent) {
      if (e.target instanceof Node && !ref.current?.contains(e.target))
        onClose(false)
    }
    function scroll(e: Event) {
      if (e.target instanceof Node && ref.current?.contains(e.target)) return
      onClose(false)
    }
    function resize() {
      onClose(false)
    }
    document.addEventListener('pointerdown', outside)
    window.addEventListener('scroll', scroll, true)
    window.addEventListener('resize', resize)
    return () => {
      document.removeEventListener('pointerdown', outside)
      window.removeEventListener('scroll', scroll, true)
      window.removeEventListener('resize', resize)
    }
  }, [onClose])
  const archived = api.historyView(session) === 'archived'
  const deleted = api.historyView(session) === 'deleted'
  const blocked = disabled || api.running(session)
  return createPortal(
    <div
      ref={ref}
      className="agent-history-context"
      role="menu"
      aria-label="创作操作"
      onContextMenu={(e) => e.preventDefault()}
      onKeyDown={(e) => {
        if (e.key === 'Escape' || e.key === 'Tab') {
          if (e.key === 'Escape') e.preventDefault()
          onClose(true)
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
          const next =
            e.key === 'Home'
              ? 0
              : e.key === 'End'
                ? buttons.length - 1
                : (index + (e.key === 'ArrowDown' ? 1 : -1) + buttons.length) %
                  buttons.length
          buttons[next]?.focus()
        }
      }}
    >
      <p>{api.sessionTitle(session)}</p>
      {deleted ? (
        <>
          <button
            role="menuitem"
            tabIndex={-1}
            disabled={disabled}
            onClick={() => onAction('restore')}
          >
            恢复记录
          </button>
          <hr />
          <button
            role="menuitem"
            tabIndex={-1}
            className="agent-history-delete"
            disabled={disabled || agentRunning}
            title={
              agentRunning
                ? '请等待 Agent 制作结束或停止后再彻底删除'
                : undefined
            }
            onClick={() => onAction('purge')}
          >
            彻底删除…
          </button>
        </>
      ) : (
        <>
          <button
            role="menuitem"
            tabIndex={-1}
            disabled={disabled}
            onClick={() => onAction('rename')}
          >
            重命名
          </button>
          <button
            role="menuitem"
            tabIndex={-1}
            disabled={disabled}
            onClick={() => onAction(session.history?.pinned ? 'unpin' : 'pin')}
          >
            {session.history?.pinned ? '取消置顶' : '置顶'}
          </button>
          <button
            role="menuitem"
            tabIndex={-1}
            disabled={blocked}
            title={api.running(session) ? '请先停止正在执行的创作' : undefined}
            onClick={() => onAction(archived ? 'unarchive' : 'archive')}
          >
            {archived ? '取消归档' : '归档'}
          </button>
          <hr />
          <button
            role="menuitem"
            tabIndex={-1}
            className="agent-history-delete"
            disabled={blocked}
            title={api.running(session) ? '请先停止正在执行的创作' : undefined}
            onClick={() => onAction('trash')}
          >
            删除
          </button>
        </>
      )}
    </div>,
    document.body,
  )
}

function HistoryDialog({
  session,
  action,
  pending,
  error,
  onClose,
  onSave,
}: {
  session: api.Session
  action: 'rename' | 'trash' | 'purge'
  pending: boolean
  error: string
  onClose: () => void
  onSave: (title: string) => void
}) {
  const ref = useRef<HTMLDialogElement>(null)
  const input = useRef<HTMLInputElement>(null)
  const [title, setTitle] = useState(api.sessionTitle(session))
  const [confirmed, setConfirmed] = useState(false)
  useEffect(() => {
    const dialog = ref.current!
    dialog.showModal()
    input.current?.select()
    return () => dialog.close()
  }, [])
  const deleting = action !== 'rename'
  const permanent = action === 'purge'
  const canSave = permanent ? confirmed : deleting || !!title.trim()
  return (
    <dialog
      ref={ref}
      className="agent-dialog agent-history-dialog"
      aria-label={
        permanent
          ? '彻底删除创作记录'
          : deleting
            ? '删除创作记录'
            : '重命名创作'
      }
      onCancel={(e) => {
        e.preventDefault()
        if (!pending) onClose()
      }}
    >
      <form
        onSubmit={(e) => {
          e.preventDefault()
          if (!pending && canSave) onSave(title)
        }}
      >
        <header>
          <h2>
            {permanent
              ? '彻底删除这条创作记录？'
              : deleting
                ? '删除这条创作记录？'
                : '重命名创作'}
          </h2>
          <button
            type="button"
            aria-label="关闭历史操作"
            disabled={pending}
            onClick={onClose}
          >
            ✕
          </button>
        </header>
        {permanent ? (
          <>
            <p>
              “{api.sessionTitle(session)}
              ”的创作需求、制作计划与执行记录将永久移除，无法恢复。
            </p>
            <p>
              关联项目、剧本、分镜、媒体文件和云端任务保留。需要释放素材空间，请到“设置
              → 素材与存储”清理。
            </p>
            <label className="agent-history-confirm">
              <input
                type="checkbox"
                checked={confirmed}
                disabled={pending}
                onChange={(e) => setConfirmed(e.target.checked)}
              />
              我确认彻底删除这条创作记录，且无法恢复
            </label>
          </>
        ) : deleting ? (
          <>
            <p>“{api.sessionTitle(session)}”将移入“最近删除”，之后可以恢复。</p>
            <p>
              只删除历史列表中的记录，不删除关联项目、剧本、分镜或媒体文件，也不会取消云端已提交的任务。
            </p>
          </>
        ) : (
          <>
            <label>
              创作名称
              <input
                ref={input}
                value={title}
                onChange={(e) => setTitle(e.target.value)}
                maxLength={80}
                required
                disabled={pending}
              />
            </label>
            <p>最多 80 字。只修改历史显示名称，不改变原始需求和剧本内容。</p>
          </>
        )}
        {error && (
          <p className="agent-error" role="alert">
            {error}
          </p>
        )}
        <footer>
          <button
            type="button"
            className="small-button"
            disabled={pending}
            onClick={onClose}
          >
            取消
          </button>
          <button
            className={`button ${deleting ? 'agent-history-delete' : 'primary'}`}
            disabled={pending || !canSave}
          >
            {pending
              ? permanent
                ? '正在删除…'
                : '正在保存…'
              : permanent
                ? '彻底删除'
                : deleting
                  ? '移入最近删除'
                  : '保存名称'}
          </button>
        </footer>
      </form>
    </dialog>
  )
}
