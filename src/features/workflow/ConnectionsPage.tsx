import { useEffect, useState } from 'react'
import { isDesktop } from '@/shared/lib/desktop'
import * as api from './api'
import type { Provider } from './model'

function normalizeBaseUrl(url: string) {
  return url.replace(/\/+$/, '')
}

function blank(): Provider {
  return {
    id: crypto.randomUUID(),
    name: '',
    kind: 'ollama',
    baseUrl: 'http://localhost:11434/api',
    model: '',
    hasKey: false,
  }
}
export function ConnectionsPage({
  onChanged,
  busy,
}: {
  onChanged: () => void
  busy: boolean
}) {
  const [providers, setProviders] = useState<Provider[]>([])
  const [form, setForm] = useState(blank)
  const [key, setKey] = useState('')
  const [clearKey, setClearKey] = useState(false)
  const [pending, setPending] = useState(false)
  const [message, setMessage] = useState('')
  const [error, setError] = useState('')
  const [deleting, setDeleting] = useState(false)
  const [availableModels, setAvailableModels] = useState<string[]>([])
  const [selectedModels, setSelectedModels] = useState<string[]>([])
  const [modelsPending, setModelsPending] = useState(false)
  const [comfyUrl, setComfyUrl] = useState('http://127.0.0.1:8188')
  const [comfyWorkflow, setComfyWorkflow] = useState('')
  const [comfyPending, setComfyPending] = useState(false)
  const [comfyMessage, setComfyMessage] = useState('')
  const [comfyError, setComfyError] = useState('')
  const [device, setDevice] = useState<api.DeviceInfo | null>(null)
  const [deviceError, setDeviceError] = useState('')
  const [devicePending, setDevicePending] = useState(false)
  const [manualVram, setManualVram] = useState('')
  const [manualRam, setManualRam] = useState('')
  useEffect(() => {
    api
      .listProviders()
      .then(setProviders)
      .catch((e: unknown) => setError(api.errorMessage(e)))
    api
      .getComfyUiConfig()
      .then((config) => {
        setComfyUrl(config.baseUrl)
        setComfyWorkflow(config.workflowJson)
      })
      .catch((e: unknown) => setComfyError(api.errorMessage(e)))
  }, [])
  const locked = !isDesktop || pending || busy || modelsPending
  const exists = providers.some((p) => p.id === form.id)
  function edit(p: Provider) {
    setForm(p)
    setKey('')
    setClearKey(false)
    setMessage('')
    setError('')
    setDeleting(false)
    setAvailableModels([])
    setSelectedModels([])
  }
  async function save() {
    setPending(true)
    setError('')
    setMessage('')
    try {
      const saved = await api.saveProvider(form, key, clearKey)
      setProviders((items) => [
        ...items.filter((p) => p.id !== saved.id),
        saved,
      ])
      setForm(saved)
      setKey('')
      setClearKey(false)
      onChanged()
      setMessage('连接已保存。可测试连接，再到画布为 Agent 选择模型。')
    } catch (e) {
      setError(api.errorMessage(e))
    } finally {
      setPending(false)
    }
  }
  async function loadModels() {
    setModelsPending(true)
    setError('')
    setMessage('')
    try {
      const savedProvider = providers.find(
        (provider) => provider.id === form.id,
      )
      const providerId =
        savedProvider &&
        savedProvider.kind === form.kind &&
        normalizeBaseUrl(savedProvider.baseUrl) ===
          normalizeBaseUrl(form.baseUrl)
          ? savedProvider.id
          : null
      const models = await api.listProviderModels(
        form.kind,
        form.baseUrl,
        key,
        providerId,
      )
      setAvailableModels(models)
      const currentSelection = models.includes(form.model) ? [form.model] : []
      setSelectedModels(currentSelection)
      setMessage(
        `已获取 ${models.length} 个模型。勾选要保存到连接列表中的模型。`,
      )
    } catch (e) {
      setError(api.errorMessage(e))
      setAvailableModels([])
      setSelectedModels([])
    } finally {
      setModelsPending(false)
    }
  }
  function toggleModel(model: string) {
    const next = selectedModels.includes(model)
      ? selectedModels.filter((item) => item !== model)
      : [...selectedModels, model]
    setSelectedModels(next)
    if (next.length) setForm((current) => ({ ...current, model: next[0]! }))
  }
  async function saveSelectedModels() {
    if (!selectedModels.length) return
    if (selectedModels.length > 100) {
      setError('一次最多保存 100 个模型')
      return
    }
    if (clearKey) {
      setError('批量保存模型时不能同时移除密钥，请先取消移除密钥选项。')
      return
    }
    setPending(true)
    setError('')
    setMessage('')
    try {
      const savedByModel = new Map(
        providers
          .filter(
            (provider) =>
              provider.kind === form.kind &&
              normalizeBaseUrl(provider.baseUrl) ===
                normalizeBaseUrl(form.baseUrl),
          )
          .map((provider) => [provider.model, provider]),
      )
      const selected = selectedModels.map((model) => {
        const existing = savedByModel.get(model)
        return {
          ...form,
          id: existing?.id ?? crypto.randomUUID(),
          name:
            selectedModels.length === 1
              ? form.name
              : `${form.name} · ${model}`.slice(0, 200),
          model,
          hasKey: existing?.hasKey ?? false,
        }
      })
      const saved = await api.saveProviders(
        selected,
        key,
        exists ? form.id : null,
      )
      setProviders((items) => {
        const next = new Map(items.map((provider) => [provider.id, provider]))
        saved.forEach((provider) => next.set(provider.id, provider))
        return [...next.values()]
      })
      setForm(saved[0]!)
      setKey('')
      setClearKey(false)
      setSelectedModels([])
      onChanged()
      setMessage(`已保存 ${saved.length} 个模型连接，可在画布节点中选择。`)
    } catch (e) {
      setError(api.errorMessage(e))
    } finally {
      setPending(false)
    }
  }
  async function test() {
    setPending(true)
    setError('')
    setMessage('')
    try {
      setMessage(await api.testProvider(form.id))
    } catch (e) {
      setError(api.errorMessage(e))
    } finally {
      setPending(false)
    }
  }
  async function remove() {
    if (!deleting) {
      setDeleting(true)
      return
    }
    setPending(true)
    try {
      await api.removeProvider(form.id)
      setProviders((items) => items.filter((p) => p.id !== form.id))
      edit(blank())
      onChanged()
    } catch (e) {
      setError(api.errorMessage(e))
    } finally {
      setPending(false)
    }
  }
  const detectedVram =
    device?.gpus.reduce((max, gpu) => Math.max(max, gpu.vramGb ?? 0), 0) ?? 0
  const vramGb = Number(manualVram) || detectedVram
  const ramGb = Number(manualRam) || device?.memoryGb || 0
  const modelAdvice = !vramGb
    ? [
        {
          title: '先检测硬件',
          detail: '读取显卡、显存和系统内存；也可手动输入显存。',
        },
      ]
    : vramGb >= 24
      ? [
          {
            title: '高显存视频工作流',
            detail:
              '可尝试 Wan 14B 等视频模型；模型量化、分辨率与帧数仍决定实际显存需求。',
          },
          {
            title: '轻量视频工作流',
            detail: 'Wan 1.3B 或 LTX 系列更适合快速试跑和较低分辨率。',
          },
        ]
      : vramGb >= 12
        ? [
            {
              title: '轻量视频工作流',
              detail:
                '优先尝试 Wan 1.3B 或 LTX 系列；14B 通常需量化、低分辨率或显存卸载。',
            },
          ]
        : vramGb >= 8
          ? [
              {
                title: '低显存视频工作流',
                detail:
                  '从 Wan 1.3B 的低分辨率/低帧数配置开始；关闭其他占显存应用。',
              },
            ]
          : [
              {
                title: '显存受限',
                detail:
                  '本地视频生成可能失败或很慢；当前应用仅支持向 ComfyUI 提交视频任务，尚未接入图片生成。',
              },
            ]
  const dirty =
    exists &&
    JSON.stringify(providers.find((p) => p.id === form.id)) !==
      JSON.stringify(form)
  return (
    <div className="connections-page">
      <p className="eyebrow">MODEL CONNECTIONS</p>
      <h1>让每位 Agent 找到合适的模型。</h1>
      <p className="section-description">
        连接本机 Ollama 或兼容 OpenAI Chat Completions 的文本服务。输入 API Key
        获取模型列表，勾选需要的模型后可一次保存多个连接；也支持手动填写模型
        ID。
      </p>
      {!isDesktop && (
        <p className="workflow-notice">
          浏览器可预览配置界面。保存密钥和调用模型，请使用桌面应用。
        </p>
      )}
      {busy && (
        <p className="workflow-notice">任务执行中，模型连接暂时只读。</p>
      )}
      <div className="connections-layout">
        <section className="connection-list" aria-label="已保存的模型连接">
          <div className="panel-heading">
            <h2>我的连接</h2>
            <button
              className="small-button"
              onClick={() => edit(blank())}
              disabled={locked}
            >
              ＋ 新建
            </button>
          </div>
          {providers.length === 0 && (
            <p className="empty-copy">
              还没有连接。先配置一个文本模型，就能开始生成故事。
            </p>
          )}
          {providers.map((p) => (
            <button
              key={p.id}
              className={`connection-item ${form.id === p.id ? 'selected' : ''}`}
              onClick={() => edit(p)}
              disabled={pending}
            >
              <span className="connection-icon">
                {p.kind === 'ollama' ? '⌂' : '↗'}
              </span>
              <span>
                <strong>{p.name}</strong>
                <small>{p.model}</small>
              </span>
              <span className="connection-type">
                {p.kind === 'ollama' ? 'Ollama' : 'API'}
              </span>
            </button>
          ))}
        </section>
        <section className="connection-editor">
          <div className="panel-heading">
            <h2>{exists ? '编辑连接' : '添加模型连接'}</h2>
            <span className="badge">文本能力</span>
          </div>
          <form
            onSubmit={(e) => {
              e.preventDefault()
              void (selectedModels.length ? saveSelectedModels() : save())
            }}
          >
            <fieldset disabled={locked} className="plain-fieldset">
              <label className="field">
                连接名称
                <input
                  value={form.name}
                  maxLength={100}
                  required
                  placeholder="例如：本地编剧 / 云端分镜"
                  onChange={(e) => setForm({ ...form, name: e.target.value })}
                />
              </label>
              <label className="field">
                接入方式
                <select
                  value={form.kind}
                  onChange={(e) => {
                    const kind = e.target.value as Provider['kind']
                    setForm({
                      ...form,
                      kind,
                      baseUrl:
                        kind === 'ollama'
                          ? 'http://localhost:11434/api'
                          : 'https://api.openai.com/v1',
                    })
                    setAvailableModels([])
                    setSelectedModels([])
                  }}
                >
                  <option value="ollama">Ollama 本地服务</option>
                  <option value="openai">OpenAI 兼容接口</option>
                </select>
              </label>
              <label className="field">
                API 根地址
                <input
                  value={form.baseUrl}
                  type="url"
                  required
                  onChange={(e) => {
                    setForm({ ...form, baseUrl: e.target.value })
                    setAvailableModels([])
                    setSelectedModels([])
                  }}
                />
                <small>
                  {form.kind === 'ollama'
                    ? '包含 /api，不要附加 /chat。请先启动 Ollama 并下载模型。'
                    : '通常以 /v1 结尾，不要附加 /chat/completions。云端使用 HTTPS。'}
                </small>
              </label>
              <label className="field">
                模型 ID
                <input
                  value={form.model}
                  maxLength={200}
                  required
                  placeholder="填写已安装或已开通的模型名称"
                  onChange={(e) => setForm({ ...form, model: e.target.value })}
                />
              </label>
              <label className="field">
                API Key{' '}
                <span className="muted">
                  {form.hasKey ? '· 已安全保存' : '· 本地服务可留空'}
                </span>
                <input
                  value={key}
                  type="password"
                  autoComplete="new-password"
                  spellCheck={false}
                  maxLength={4096}
                  placeholder={
                    form.hasKey ? '留空保留原密钥' : '输入服务商提供的密钥'
                  }
                  onChange={(e) => {
                    setKey(e.target.value)
                    setAvailableModels([])
                    setSelectedModels([])
                  }}
                />
              </label>
              {form.hasKey && (
                <label className="check-field">
                  <input
                    type="checkbox"
                    checked={clearKey}
                    onChange={(e) => setClearKey(e.target.checked)}
                  />
                  移除已保存的密钥
                </label>
              )}
              <p className="field-hint">
                API Key 优先保存在系统凭据库；Windows 凭据库不可用时，会使用当前
                Windows
                账户加密后保存到本地数据库。密钥不会明文落盘，也不会随工作流导出。获取模型列表和连接测试不会发起生成请求。
              </p>
              <div className="form-actions">
                <button
                  className="button secondary"
                  type="button"
                  disabled={!form.baseUrl.trim() || modelsPending}
                  onClick={() => void loadModels()}
                >
                  {modelsPending ? '获取中…' : '获取模型列表'}
                </button>
              </div>
              {availableModels.length > 0 && (
                <section className="model-picker" aria-label="可用模型列表">
                  <div className="panel-heading">
                    <div>
                      <h3>可用模型</h3>
                      <small>
                        勾选需要保存的模型。已选 {selectedModels.length} / 最多
                        100 个
                      </small>
                    </div>
                    <div className="form-actions">
                      <button
                        className="text-button"
                        type="button"
                        onClick={() => {
                          const selected = availableModels.slice(0, 100)
                          setSelectedModels(selected)
                          if (selected.length)
                            setForm((current) => ({
                              ...current,
                              model: selected[0]!,
                            }))
                          if (availableModels.length > 100)
                            setError('单次最多选择 100 个模型，已选前 100 个。')
                        }}
                      >
                        全选（最多 100）
                      </button>
                      <button
                        className="text-button"
                        type="button"
                        onClick={() => setSelectedModels([])}
                      >
                        清空
                      </button>
                    </div>
                  </div>
                  <div className="model-picker-list">
                    {availableModels.map((model) => (
                      <label className="model-picker-item" key={model}>
                        <input
                          type="checkbox"
                          checked={selectedModels.includes(model)}
                          onChange={() => toggleModel(model)}
                          disabled={
                            !selectedModels.includes(model) &&
                            selectedModels.length >= 100
                          }
                        />
                        <span>{model}</span>
                        {providers.some(
                          (provider) =>
                            provider.kind === form.kind &&
                            normalizeBaseUrl(provider.baseUrl) ===
                              normalizeBaseUrl(form.baseUrl) &&
                            provider.model === model,
                        ) && <small>已在连接列表</small>}
                      </label>
                    ))}
                  </div>
                </section>
              )}
              <div className="form-actions">
                <button className="button primary" type="submit">
                  {pending
                    ? '处理中…'
                    : selectedModels.length
                      ? `保存所选模型（${selectedModels.length}）`
                      : '保存连接'}
                </button>
                <button
                  className="button secondary"
                  type="button"
                  disabled={!exists || dirty || !!key || clearKey}
                  onClick={() => void test()}
                >
                  测试连接
                </button>
                {exists && (
                  <button
                    className="text-button danger"
                    type="button"
                    onClick={() => void remove()}
                  >
                    {deleting ? '确认删除连接与密钥' : '删除连接'}
                  </button>
                )}
              </div>
            </fieldset>
          </form>
          {error && (
            <p className="workflow-error" role="alert">
              {error}
            </p>
          )}
          {message && (
            <p className="workflow-notice" role="status">
              {message}
            </p>
          )}
        </section>
      </div>
      <section className="connection-editor media-connection-editor">
        <div className="panel-heading">
          <h2>ComfyUI 本地媒体服务</h2>
          <span className="badge">视频任务连接</span>
        </div>
        <p className="section-description">
          配置本机 ComfyUI
          服务地址并测试状态接口。此连接仅访问本机回环地址，不会提交工作流或开始生成。
        </p>
        {!isDesktop && (
          <p className="workflow-notice">
            浏览器预览不会保存 ComfyUI 配置或连接本地服务，请在桌面应用中设置。
          </p>
        )}
        <div className="device-setup-card">
          <div className="panel-heading">
            <h3>设备检测与模型建议</h3>
            <button
              className="small-button"
              disabled={!isDesktop || devicePending}
              onClick={() => {
                setDevicePending(true)
                setDeviceError('')
                void api
                  .scanDevice()
                  .then((result) => {
                    setDevice(result)
                    setManualRam(result.memoryGb?.toFixed(0) ?? '')
                    setManualVram(
                      String(
                        Math.max(
                          0,
                          ...result.gpus.map((gpu) => gpu.vramGb ?? 0),
                        ),
                      ),
                    )
                  })
                  .catch((error: unknown) =>
                    setDeviceError(api.errorMessage(error)),
                  )
                  .finally(() => setDevicePending(false))
              }}
            >
              {devicePending ? '检测中…' : '自动检测设备'}
            </button>
          </div>
          {device && (
            <div className="device-summary">
              <p>
                <strong>系统 / 处理器：</strong>
                {device.os} · {device.cpu}
              </p>
              <p>
                <strong>系统内存：</strong>
                {device.memoryGb
                  ? `${device.memoryGb.toFixed(0)} GB`
                  : '未检测到'}
              </p>
              <p>
                <strong>显卡：</strong>
                {device.gpus.length
                  ? device.gpus
                      .map(
                        (gpu) =>
                          `${gpu.name}${gpu.vramGb ? `（${gpu.vramGb.toFixed(1)} GB 显存）` : '（显存未知）'}`,
                      )
                      .join('；')
                  : '未检测到'}
              </p>
              {device.notes.map((note) => (
                <small key={note}>{note}</small>
              ))}
            </div>
          )}
          {deviceError && (
            <p className="workflow-error" role="alert">
              {deviceError}
            </p>
          )}
          <div className="device-manual-inputs">
            <label className="field">
              手动校正显卡专用显存（GB）
              <input
                type="number"
                min="0"
                max="256"
                step="0.5"
                value={manualVram}
                onChange={(event) => setManualVram(event.target.value)}
                placeholder="例如 12"
              />
            </label>
            <label className="field">
              手动校正系统内存（GB）
              <input
                type="number"
                min="0"
                max="2048"
                step="1"
                value={manualRam}
                onChange={(event) => setManualRam(event.target.value)}
                placeholder="例如 32"
              />
            </label>
          </div>
          <div className="model-advice-list">
            <strong>
              当前建议 {vramGb > 0 ? `· ${vramGb.toFixed(1)} GB 显存` : ''}
            </strong>
            {modelAdvice.map((item) => (
              <p key={item.title}>
                <b>{item.title}</b>：{item.detail}
              </p>
            ))}
            {ramGb > 0 && ramGb < 16 && (
              <p>
                系统内存约 {ramGb.toFixed(0)}{' '}
                GB；大型视频模型可能需要更多内存或使用显存卸载。
              </p>
            )}
          </div>
          <div className="form-actions">
            <a
              className="button primary"
              href="https://github.com/Comfy-Org/workflow_templates/raw/refs/heads/main/templates/text_to_video_wan.json"
              target="_blank"
              rel="noreferrer"
            >
              下载官方 Wan 2.1 视频工作流（1.3B）
            </a>
            <a
              className="button secondary"
              href="https://huggingface.co/Comfy-Org/Wan_2.1_ComfyUI_repackaged"
              target="_blank"
              rel="noreferrer"
            >
              查看官方模型仓库
            </a>
          </div>
          <p className="field-hint">
            官方工作流是可导入 ComfyUI 的 JSON，不包含权重本体；模板包含
            Comfy-Org 提供的模型文件来源信息。下载后在 ComfyUI
            中打开该工作流，若版本支持，会提示获取缺失模型（总计约 9.8
            GB，请先确认磁盘空间）。若没有自动下载提示，可按工作流中的模型文件名及仓库目录手动放入
            models/diffusion_models、models/text_encoders 和 models/vae。该 1.3B
            工作流是较轻量的起点，分辨率与帧数仍会显著影响显存占用。要在本应用逐镜头队列中使用，请先在
            ComfyUI 中以 API 格式导出，再将正向提示词替换为 {'{{prompt}}'}{' '}
            并粘贴到下方模板框；原始官方下载工作流是画布格式，不能直接提交到
            /prompt 接口。
          </p>
          <div className="form-actions">
            <a
              className="button primary"
              href="https://comfy.org/download"
              target="_blank"
              rel="noreferrer"
            >
              前往 ComfyUI 官方安装器
            </a>
            <a
              className="button secondary"
              href="https://docs.comfy.org/"
              target="_blank"
              rel="noreferrer"
            >
              查看官方模型与工作流指南
            </a>
          </div>
          <p className="field-hint">
            ComfyUI
            官方安装器会在安装确认页检测设备、选择适配构建并显示下载体积；本应用不会代替你执行安装。模型推荐仅按显存给出起点，量化、分辨率、帧数和自定义节点会改变硬件需求。模型下载和许可条款请在官方工作流/模型来源处确认。
          </p>
        </div>
        <form
          onSubmit={(event) => {
            event.preventDefault()
            setComfyPending(true)
            setComfyError('')
            setComfyMessage('')
            void api
              .saveComfyUiConfig({
                baseUrl: comfyUrl,
                workflowJson: comfyWorkflow,
              })
              .then(() => setComfyMessage('ComfyUI 地址已保存到本机。'))
              .catch((e: unknown) => setComfyError(api.errorMessage(e)))
              .finally(() => setComfyPending(false))
          }}
        >
          <fieldset
            className="plain-fieldset"
            disabled={locked || comfyPending}
          >
            <label className="field">
              本地 API 地址
              <input
                type="url"
                required
                value={comfyUrl}
                placeholder="http://127.0.0.1:8188"
                onChange={(event) => setComfyUrl(event.target.value)}
              />
              <small>仅允许 localhost、127.0.0.1 或 ::1 的 HTTP 地址。</small>
            </label>
            <label className="field">
              ComfyUI API 工作流模板
              <textarea
                rows={12}
                className="code-input"
                maxLength={2_000_000}
                value={comfyWorkflow}
                placeholder={
                  '粘贴 ComfyUI「Save (API Format)」导出的 JSON 工作流，并将正面提示词文本替换为 {{prompt}}；可选使用 {{negative_prompt}}。'
                }
                onChange={(event) => setComfyWorkflow(event.target.value)}
              />
              <small>
                模板 JSON
                保存在本机数据库。任务提交时，应用会替换这两个占位符并使用
                ComfyUI 的 /prompt 接口。
              </small>
            </label>
            <div className="form-actions">
              <button
                className="button primary"
                type="submit"
                disabled={!isDesktop}
              >
                保存 ComfyUI 地址
              </button>
              <button
                className="button secondary"
                type="button"
                disabled={!isDesktop || comfyPending}
                onClick={() => {
                  setComfyPending(true)
                  setComfyError('')
                  setComfyMessage('')
                  void api
                    .testComfyUiConnection()
                    .then(setComfyMessage)
                    .catch((e: unknown) => setComfyError(api.errorMessage(e)))
                    .finally(() => setComfyPending(false))
                }}
              >
                测试本地服务
              </button>
            </div>
          </fieldset>
        </form>
        {comfyError && (
          <p className="workflow-error" role="alert">
            {comfyError}
          </p>
        )}
        {comfyMessage && (
          <p className="workflow-notice" role="status">
            {comfyMessage}
          </p>
        )}
        <p className="field-hint">
          当前支持安全的本地 ComfyUI
          地址配置、模板映射、逐镜头任务提交与状态恢复；模型由官方安装器和模型来源管理。本机视频文件下载、素材预览、版本管理和成片合成仍待实现。
        </p>
      </section>
    </div>
  )
}
