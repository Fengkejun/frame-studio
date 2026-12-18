import type { RuntimeStatus } from '@/shared/types/desktop'
import { Icon } from '@/shared/ui/Icon'
import { RuntimePanel } from './RuntimePanel'

export function WorkspacePage({
  status,
  onRetry,
  onWorkflow,
  onConnections,
}: {
  status: RuntimeStatus
  onRetry: () => void
  onWorkflow: () => void
  onConnections: () => void
}) {
  return (
    <div className="workspace-page">
      <section className="hero" aria-labelledby="welcome-title">
        <div className="hero-copy">
          <p className="eyebrow">YOUR CREATIVE SPACE</p>
          <h1 id="welcome-title">
            从一个想法，
            <br />
            <span>到一段好故事。</span>
          </h1>
          <p className="hero-description">
            欢迎来到帧序。你的 AI 影像创作工作台，
            <br className="desktop-break" />
            从这里开始。
          </p>
          <button className="button primary" onClick={onWorkflow}>
            打开工作流画布
            <Icon name="arrow" />
          </button>
          <div className="hero-caption">
            <span className="status-dot" />
            桌面框架 · 初始版本
          </div>
        </div>
        <div className="frame-art" aria-hidden="true">
          <div className="frame-label">FRAME / 001</div>
          <div className="film-frame back" />
          <div className="film-frame front">
            <div className="frame-corner tl" />
            <div className="frame-corner tr" />
            <div className="frame-corner bl" />
            <div className="frame-corner br" />
            <span className="crosshair">+</span>
            <span className="frame-word">
              MAKE
              <br />
              ROOM FOR
              <br />
              <em>ideas.</em>
            </span>
            <span className="frame-time">00 : 00 : 00</span>
          </div>
          <span className="frame-bottom">THE NEXT FRAME IS YOURS.</span>
        </div>
      </section>
      <div className="workspace-bottom">
        <section className="next-section" aria-labelledby="next-title">
          <div className="section-heading">
            <div>
              <p className="eyebrow">START HERE</p>
              <h2 id="next-title">从想法到短视频</h2>
            </div>
            <span className="badge">新手流程</span>
          </div>
          <p className="section-description">
            你只需提供创意或剧本。AI
            会自动编写故事、拆分镜头并生成画面与运镜提示词；确认后即可批量提交视频任务。
          </p>
          <button
            className="coming-row coming-row-button"
            onClick={onConnections}
          >
            <span className="feature-symbol">1</span>
            <div>
              <h3>连接文本模型</h3>
              <p>
                添加 Ollama 或兼容 OpenAI 的模型服务；可用 API Key
                获取模型列表并批量保存需要的模型。
              </p>
            </div>
            <span className="coming-label">开始设置 →</span>
          </button>
          <button className="coming-row coming-row-button" onClick={onWorkflow}>
            <span className="feature-symbol">2</span>
            <div>
              <h3>写下创意，AI 自动编剧和拆镜</h3>
              <p>
                在创作需求中描述主题、人物和风格；运行整个工作流后，AI
                会生成剧情、镜头切换与视频提示词，无需导演经验。
              </p>
            </div>
            <span className="coming-label">打开画布 →</span>
          </button>
          <button
            className="coming-row coming-row-button"
            onClick={onConnections}
          >
            <span className="feature-symbol">3</span>
            <div>
              <h3>准备 ComfyUI 视频模型</h3>
              <p>
                按设备建议安装 ComfyUI，并下载官方 Wan 示例工作流及所需模型。
              </p>
            </div>
            <span className="coming-label">查看准备步骤 →</span>
          </button>
          <button className="coming-row coming-row-button" onClick={onWorkflow}>
            <span className="feature-symbol">4</span>
            <div>
              <h3>逐镜头提交视频</h3>
              <p>在视频工作流选择镜头并提交到本机 ComfyUI。</p>
            </div>
            <span className="coming-label">打开画布 →</span>
          </button>
          <p className="footnote">
            当前支持故事、分镜和视频任务提交；图片生成、视频文件导入与剪辑合成尚未接入。
          </p>
        </section>
        <RuntimePanel status={status} onRetry={onRetry} />
      </div>
    </div>
  )
}
