# Frame Studio v2.0 完整重构与开发执行计划

> **文档定位**：本计划为面向 Coding Agent 的**可执行主控重构蓝图**（Agent-Executable Master Plan）。本文档不包含任何直接代码改动；后续开发 Agent 可直接按 Phase 0 → Phase 6 的原子任务卡逐项领取、实现并运行自动化验收门禁。

---

## 1. 项目愿景、现状审计与外部仓库复用决策

### 1.1 目标产品定位

将当前 `frame-studio`（v0.1.0，仅支持基础文本编剧/分镜与单模板 ComfyUI 队列）重构升级为**本地优先的 AI 动漫短视频导演 Agent + 无限画布创作平台**，核心实现四大闭环：

1. **角色造型与强一致性闭环（核心防跑偏）**：先构建角色圣经（外观 DNA、三视图、表情九宫格、服装/年龄状态、专属 LoRA、专属音色），再让后续所有故事分镜、生图、生视频、配音强制绑定角色锚点。
2. **AI 动漫导演 Agent 编排闭环**：通过自然语言对话 + Skill 风格/分镜技能包 + 原子画布操作协议（Canvas Ops / MCP），让 Agent 自动完成「大纲 → 剧本 → 角色绑定 → 分镜拆解 → 节点建图 → 提交渲染 → 一致性质检」。
3. **ComfyReel 级无限画布创作闭环**：支持自由无限画布与 5 步引导式制片模式无缝互通，具备多模态节点（文本/角色/图片/视频/音频/风格/3D导演台/编组宏）、5 段式「影视指导」参数栏、图片局部编辑工具（宫格切分/遮罩重绘/高清/多角度）与资产版本管理。
4. **本地推理与后期成片闭环**：深度集成 **ComfyUI**（WebSocket 实时进度与潜空间预览、动态模板槽位、模型/LoRA 自动发现、图片上传与产物自动入库）+ 本地 **FFmpeg** 非线性时间线剪辑与工具中心。

### 1.2 当前代码库（`frame-studio`）资产审计

| 现有模块        | 文件路径                                                                                                                                                                                                                                                                                                                     | 当前能力                                                                                                                                                                         | 重构处置决策                                                                                                                          |
| --------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------- |
| 应用壳与主题    | [App.tsx](file:///c:/Users/Mr.J/MyProfile/AiVideoWorkflow/frame-studio/src/app/App.tsx), [tokens.css](file:///c:/Users/Mr.J/MyProfile/AiVideoWorkflow/frame-studio/src/app/tokens.css)                                                                                                                                       | 4 页签导航、深浅色主题、桌面/浏览器模式标识                                                                                                                                      | **升级扩展**：重构为左导航工作空间（工作台/制片向导/无限画布/角色造型室/资产与Skill库/AI剪辑台/工具中心/引擎设置）                    |
| 节点画布与校验  | [WorkflowPage.tsx](file:///c:/Users/Mr.J/MyProfile/AiVideoWorkflow/frame-studio/src/features/workflow/WorkflowPage.tsx), [model.ts](file:///c:/Users/Mr.J/MyProfile/AiVideoWorkflow/frame-studio/src/features/workflow/model.ts)                                                                                             | `@xyflow/react` v12、4 类文本节点、单输入限制（`*d > 1` 报错）                                                                                                                   | **核心重构**：保留 `@xyflow/react` 底层引擎，打破单输入限制，升级为具名多端口多模态无限画布 + Zustand 分层 Store                      |
| Rust 后端与存储 | [mod.rs](file:///c:/Users/Mr.J/MyProfile/AiVideoWorkflow/frame-studio/src-tauri/src/workflow/mod.rs), [storage.rs](file:///c:/Users/Mr.J/MyProfile/AiVideoWorkflow/frame-studio/src-tauri/src/workflow/storage.rs), [types.rs](file:///c:/Users/Mr.J/MyProfile/AiVideoWorkflow/frame-studio/src-tauri/src/workflow/types.rs) | SQLite WAL (`user_version=3`)、DAG 顺序执行、崩溃中断恢复                                                                                                                        | **保留骨架并演进**：新增 SQLite v4–v6 表（项目/角色/资产/模板/Skill/任务/时间线），DAG 升级为多输入并发可调度任务引擎                 |
| 模型连接与安全  | [providers.rs](file:///c:/Users/Mr.J/MyProfile/AiVideoWorkflow/frame-studio/src-tauri/src/workflow/providers.rs), [ConnectionsPage.tsx](file:///c:/Users/Mr.J/MyProfile/AiVideoWorkflow/frame-studio/src/features/workflow/ConnectionsPage.tsx)                                                                              | Ollama/OpenAI 兼容接口、OS Keyring + Windows DPAPI 密钥加密、硬件检测 [device.rs](file:///c:/Users/Mr.J/MyProfile/AiVideoWorkflow/frame-studio/src-tauri/src/workflow/device.rs) | **保留复用并增强**：增加 Vision/多模态与 Tool Calling 支持、扩展显存分级模板推荐、支持云端/局域网 ComfyUI 显式开关                    |
| ComfyUI 集成    | [comfyui.rs](file:///c:/Users/Mr.J/MyProfile/AiVideoWorkflow/frame-studio/src-tauri/src/workflow/comfyui.rs)                                                                                                                                                                                                                 | 回环地址检测、单全局模板 `{{prompt}}` 替换、`/prompt` 提交、`/history` 轮询                                                                                                      | **深度重写**：拆分为 `src-tauri/src/comfyui/` 模块，新增 WebSocket、`/upload/image`、`/object_info`、`/view` 自动落盘与多模板槽位引擎 |
| 桌面安全与测试  | [tauri.conf.json](file:///c:/Users/Mr.J/MyProfile/AiVideoWorkflow/frame-studio/src-tauri/tauri.conf.json), [app.spec.ts](file:///c:/Users/Mr.J/MyProfile/AiVideoWorkflow/frame-studio/tests/app.spec.ts), [desktop-smoke.mjs](file:///c:/Users/Mr.J/MyProfile/AiVideoWorkflow/frame-studio/scripts/desktop-smoke.mjs)        | 严格 CSP、Playwright + Cargo Clippy + 桌面冒烟脚本                                                                                                                               | **保留门禁并增量补充**：新增自定义本地媒体协议 CSP 放行与各阶段自动化测试                                                             |

### 1.3 两个指定 GitHub 仓库的源码审计与二次开发策略

> [!IMPORTANT]
> 以下策略基于对两个仓库真实文件树、依赖配置和核心源码的直接核查，避免盲目集成导致技术债或架构死路。

#### A. `https://github.com/Fengkejun/infinite-canvas.git`（v0.20.0，MIT）

- **实测技术栈**：React 19.2 + Vite 7 + TypeScript + Zustand 5 + Tailwind CSS 4 + localForage (IndexedDB) + `canvas-agent`（Express 5 + `@modelcontextprotocol/sdk` + **35 个画布 MCP 工具**）+ `@infinite-canvas/plugin-sdk`（esbuild 节点插件运行时）+ `canvas-proxy`。
- **应该复用的核心资产（Take）**：
  1. **Agent-Canvas 原子操作协议**：直接参考并适配 `canvas-agent/src/canvas/{schemas,operations,tools}.ts` 的原子变更集设计（`canvas_get_state` / `canvas_apply_ops` / `canvas_undo_ops` / `canvas_create_image_prompt_flow` / `canvas_run_generation`），作为内置 AI 导演 Agent 与可选外部 MCP Server 的统一操纵接口。
  2. **多模态节点体验与图像编辑工具链**：参考其 `web/src/components/canvas/` 中的图片节点工具（宫格切分、遮罩涂抹重绘、裁剪、高清放大、多角度、参考图引用 `canvas-resource-references.ts`）与 `node-registry.ts` 注册机制。
  3. **可扩展节点插件 & 自定义模型适配器**：参考 `plugins/canvas/sdk/` 与 `model-plugin.ts` 的扩展契约，保留未来扩展自定义节点的能力。
- **必须规避的缺陷（Do NOT Copy Directly）**：
  1. **禁止照搬 `web/src/pages/canvas/project.tsx`**：该单文件高达 ~195 KB（4000+ 行），高度耦合，必须按领域拆分为独立组件与 Zustand Slice。
  2. **不替换底层持久化为 IndexedDB**：`infinite-canvas` 明确无 Schema 迁移机制；本系统坚持以 `frame-studio` 的 **Rust + SQLite + 本地内容寻址资产文件库** 为唯一真相源（Single Source of Truth）。
  3. **画布渲染引擎选型决策**：保留 `frame-studio` 现有的 **`@xyflow/react` v12**（原生支持视口虚拟化、高性能自定义节点、多具名 Handle、MiniMap、框选与分组），在其上复刻 `infinite-canvas` 与 `ComfyReel` 的视觉交互与节点体验，避免重复造底层碰撞/连线轮子。

#### B. `https://github.com/Fengkejun/stable-diffusion.git`

> [!WARNING]
> **关键风险预警**：经核查，`Fengkejun/stable-diffusion` 是 2022 年原始 **CompVis/stable-diffusion** 研究代码库（Python 3.8.5、PyTorch 1.11.0、CUDA 11.3、仅提供 `scripts/txt2img.py` / `img2img.py` / `inpaint.py` 命令行脚本），**不包含 Web API、ComfyUI 节点、SDXL/Flux/Qwen-Image/Wan 视频模型，也不支持 LoRA / ControlNet / IP-Adapter / PuLID 角色一致性能力**，且在现代 RTX 40/50 显卡与 Python 3.10+ 环境中存在严重依赖冲突。

- **务实集成方案（双引擎抽象，而非强行依赖旧栈）**：
  1. **主本地推理引擎 = ComfyUI**：ComfyUI 原生即可直接加载 `stable-diffusion` 系列的 `.ckpt` / `.safetensors` 权重，同时无缝支持现代动漫生图（Flux / SDXL / Qwen-Image / Z-Image）、角色锁脸（IP-Adapter FaceID / PuLID / InstantID / Flux Redux）、视频生成（Wan 2.1/2.2 / LTX-2）和语音/配乐（CosyVoice / Kokoro / ACE-Step）。
  2. **可选遗留 SD 适配层（`MediaEngineAdapter` Trait）**：在 Rust 后端设计统一的 `MediaBackend` 抽象（`ComfyUiBackend` | `SdWorkerBackend` | `CloudApiBackend`）。若用户有基于 `Fengkejun/stable-diffusion` 魔改的自定义 Python 采样脚本或研究权重，可通过一个独立的轻量 FastAPI Sidecar（`sidecars/sd-worker/`，兼容现代 `diffusers` 或隔离 Conda 环境调用 `ldm`）暴露标准 `/v1/sd/txt2img`、`/v1/sd/img2img`、`/v1/sd/inpaint` 接口接入，确保核心主架构不被 2022 依赖锁死。

### 1.4 参考站点功能对标矩阵（ComfyReel V2 & GonghaoSnail Workflow）

| 功能域                                                                                                          | 对标参考来源                         | 本项目重构目标与落位                                         | 优先级    |
| --------------------------------------------------------------------------------------------------------------- | ------------------------------------ | ------------------------------------------------------------ | --------- |
| 全屏暗色无限画布、5 卡片空态引导、左下悬浮 Dock、右下快捷键/小地图/缩放、`Ctrl+G` 编组存为工具箱宏              | `comfyreel/assets/demo.html` (V2)    | Phase 2 完整落地于 `features/canvas/`                        | **P0**    |
| 7+ 核心节点（文本/角色/文生图/图生图/视频导演/音频/风格与特效/编组）+ 选中悬浮 Composer + 上下文顶部工具栏      | `comfyreel` + `infinite-canvas`      | Phase 2 落地核心节点与 12+ 高频图像/视频/音频快捷工具        | **P0**    |
| 5 段式「影视指导」栏（风格+多LoRA栈 / 配色 / 构图 / 相机 / 运镜与节奏+多镜头）+ 导演台结构化格式化              | `comfyreel` V2                       | Phase 2 & Phase 4 落地，统一编译为提示词与工作流参数         | **P0**    |
| 角色造型室（多属性角色库、3 种建角路径、多状态管理、三视图/表情九宫格、服装造型、音色绑定）                     | `comfyreel` 角色造型室               | Phase 3 完整落地于 `features/characters/` + 四重防跑偏编译器 | **P0**    |
| 资产管理抽屉（画布/资产双标签、搜索/星标/类型/分类标签）+ 生成历史 + 不可变资产版本                             | `comfyreel` 资产管理                 | Phase 0 & Phase 2 落地于 `features/assets/` + 本地文件库     | **P0**    |
| 5 步制片工作流引导（剧本→风格Skill→分镜提示词→画布生成→AI剪辑成片）+ 风格库/特效库/Agent Skill 库               | `gonghaosnail.com/workflow`          | Phase 4 落地 Skill 引擎与双模式视图（引导式 ↔ 自由画布）     | **P0/P1** |
| AI 剪辑工作台（多轨时间线、自然语言 AI 粗剪、字幕/配音/BGM、FFmpeg 导出成片）                                   | `workflow` (`/ai-editing`, SnailCut) | Phase 5 落地于 `features/timeline/` + Rust FFmpeg 封装       | **P1**    |
| 本地工具中心（关键帧提取、宫格切分、视频裁剪/压缩、音频提取/静音切分、LUT 调色、人脸修复）                      | `workflow` (`/tools`)                | Phase 5 落地于 `features/tools/`（离线本地运行）             | **P1**    |
| 3D 导演台（Three.js 3D 场景/模板、可摆姿人偶、360° 全景、机位 FOV/轨迹、0–10s 动画时间轴、线稿/深度导出回画布） | `comfyreel` 3D 导演台 V2             | Phase 6 落地于 `features/director3d/`                        | **P2**    |

---

## 2. 目标系统架构设计

### 2.1 分层架构总览

```mermaid
flowchart TB
    subgraph UI["前端层 · React 19 + TypeScript + Zustand + @xyflow/react"]
        ModeSwitch["双模式视图外壳：引导式制片向导 ↔ 无限画布工作台"]
        CanvasUI["无限画布引擎 (nodes / composer / toolbar / minimap / image-editor)"]
        CharUI["角色造型室 (角色圣经 / 状态变体 / 三视图 / 音色)"]
        AgentUI["AI 动漫导演 Agent 侧边栏 (对话 / 审批 / 执行轨迹 / Skill 选择)"]
        AssetUI["资产管理抽屉 & Skill 风格/特效库 & 工具箱宏"]
        TimelineUI["AI 剪辑工作台 (多轨时间线) & 本地工具中心"]
        Dir3DUI["3D 导演台 (Three.js 场景/骨骼/机位/时间轴 · Phase 6)"]
    end

    subgraph Orchestration["编排与协议层"]
        Store["Zustand 分层 Store (project / canvas / character / asset / job / agent)"]
        Compiler["防跑偏编译管道 (Prompt + Character DNA + LoRA + RefImg + Guard)"]
        AgentOps["原子 Canvas Ops 引擎 (对标 infinite-canvas 35 工具)"]
        SkillEngine["Skill / 模板槽位解析器 (@prompt / @char_face / @start_frame ...)"]
    end

    subgraph IPC["Tauri 2 安全 IPC & 自定义协议层"]
        Commands["类型化 Rust Commands (invoke) + Tauri Events (进度推送)"]
        MediaProto["media:// 本地受控资产协议 (流式图片/视频/音频预览)"]
    end

    subgraph Backend["Rust 原生核心层 · src-tauri/src"]
        DB["SQLite WAL v4+ (projects/characters/assets/templates/jobs/skills/timelines)"]
        AssetFS["内容寻址本地资产库 (SHA-256 去重 + 缩略图生成)"]
        JobScheduler["异步多类型任务调度器 (DAG + 独立单任务 + 取消/恢复)"]
        LlmClient["LLM & VLM 客户端 (Ollama / OpenAI / Tool Calling / 质检)"]
        ComfyClient["ComfyUI 深度客户端 (HTTP + WebSocket + Upload + ObjectInfo + View)"]
        FfmpegRunner["本地 FFmpeg 合成与工具执行器"]
        McpBridge["可选本地 MCP Server (对外暴露 Canvas Ops 给 Codex/Claude)"]
    end

    subgraph LocalEngines["外部 / 本地推理服务"]
        ComfyUI["本地/局域网 ComfyUI (生图/锁脸/生视频/配音/配乐)"]
        OllamaAPI["本地 Ollama / 云端 LLM+VLM API"]
        SdSidecar["可选 legacy sd-worker (FastAPI 承接 Fengkejun/stable-diffusion)"]
    end

    UI --> Orchestration
    Orchestration --> IPC
    IPC --> Backend
    LlmClient --> OllamaAPI
    ComfyClient --> ComfyUI
    JobScheduler --> SdSidecar
    Backend --> DB
    Backend --> AssetFS
```

### 2.2 重构后目标目录结构（`frame-studio/`）

```text
frame-studio/
├── src/
│   ├── app/
│   │   ├── App.tsx                       # 精简应用壳（工作空间路由、全局快捷键、任务状态栏）
│   │   ├── Sidebar.tsx                   # 左侧主导航（工作台/制片向导/画布/角色/资产与Skill/剪辑台/工具/设置）
│   │   ├── styles.css
│   │   └── tokens.css                    # 暗金/深空/浅色多主题 Design Tokens
│   ├── stores/                           # Zustand 分层状态（取代巨石 hook）
│   │   ├── useProjectStore.ts            # 项目列表、当前项目、引导模式↔画布模式同步
│   │   ├── useCanvasStore.ts             # 节点、多端口连线、视口、编组、历史栈（撤销/重做）
│   │   ├── useCharacterStore.ts          # 角色圣经、状态、锚点图、音色绑定
│   │   ├── useAssetStore.ts              # 资产索引、筛选、收藏、标签、生成历史
│   │   ├── useSkillStore.ts              # 风格库、特效库、提示词守卫、Agent Skill、工具箱宏
│   │   ├── useJobStore.ts                # 统一任务队列、WebSocket 实时进度与潜空间预览
│   │   ├── useAgentStore.ts              # 导演 Agent 对话、Tool Call 执行日志与待确认动作
│   │   └── useTimelineStore.ts           # NLE 多轨时间线状态
│   ├── features/
│   │   ├── workspace/                    # 首页：最近项目、5步制片总览、环境健康卡片
│   │   ├── wizard/                       # 5步引导式制片向导（与画布共享同一 project 状态）
│   │   ├── canvas/                       # 【重构核心】无限画布工作台（严格控制单文件 ≤400行）
│   │   │   ├── CanvasPage.tsx
│   │   │   ├── EmptyStarterGrid.tsx      # 5卡片空态引导
│   │   │   ├── FloatingDock.tsx          # 左下悬浮栏（+节点/资产/素材库/角色室/历史/引擎）
│   │   │   ├── CanvasControls.tsx        # 右下快捷键/小地图/缩放
│   │   │   ├── nodeRegistry.ts           # 节点元数据、端口类型定义、兼容连接矩阵
│   │   │   ├── nodes/                    # 独立节点渲染组件（Text/Character/Image/Video/Audio/Style/Group/Director3D）
│   │   │   ├── composer/                 # 选中节点下方悬浮 Composer + 5段式「影视指导」栏
│   │   │   ├── toolbar/                  # 节点顶部上下文工具栏（12+ 图片/视频/音频快捷工具）
│   │   │   ├── editors/                  # 图像编辑弹窗（宫格切分/Mask涂抹重绘/裁剪/反推提示词）
│   │   │   └── ops/                      # 原子 Canvas Ops 实现（供 UI 快捷键 + Agent + MCP 共享）
│   │   ├── characters/                   # 角色造型室（角色库、3种创建、5页签造型编辑器、三视图流）
│   │   ├── assets/                       # 资产管理抽屉 + 素材库（风格库/特效库/工具箱）+ 历史记录
│   │   ├── agent/                        # AI 动漫导演 Agent 面板、Skill 选择器、一致性质检报告
│   │   ├── timeline/                     # AI 剪辑工作台（多轨时间线、自然语言粗剪、成片导出）
│   │   ├── tools/                        # 本地离线工具中心（关键帧/切分/裁切/音频提取/LUT）
│   │   ├── director3d/                   # Phase 6：Three.js 3D 导演台（场景/人偶/机位/时间轴）
│   │   ├── connections/                  # 模型连接、ComfyUI 模板库管理器、模型发现、硬件分级
│   │   └── settings/                     # 外观、存储路径、FFmpeg 路径、安全与远程 ComfyUI 开关
│   └── shared/
│       ├── lib/desktop.ts                # 唯一前端 IPC 入口 + Tauri Event 订阅器
│       ├── lib/mediaUrl.ts               # media:// 资产 URL 解析与预览降级
│       ├── schemas/                      # 全域 Zod 强校验 Schema（与 Rust types 1:1 对齐）
│       └── ui/                           # 通用原子组件（Drawer/Modal/Tabs/Badge/Slider/Icon）
├── src-tauri/
│   ├── src/
│   │   ├── main.rs & lib.rs              # Tauri 注册中心（Commands + media:// 协议 + Event 广播）
│   │   ├── db/                           # SQLite 连接池、Schema 迁移（v3→v4→v5→v6）与各表 DAO
│   │   ├── assets/                       # 内容寻址文件存储、SHA-256、缩略图生成、media:// 协议处理
│   │   ├── comfyui/                      # ComfyUI 客户端：HTTP API、WS 实时监听、模板槽位编译器、模型发现
│   │   ├── engines/                      # 统一 MediaBackend Trait（ComfyUI / 可选 SD Worker / Cloud API）
│   │   ├── llm/                          # Ollama & OpenAI Chat + Vision + Tool Calling + 密钥安全
│   │   ├── agent/                        # 导演 Agent 循环、Prompt 编译器（防跑偏）、Skill 加载器
│   │   ├── workflow/                     # 多端口 DAG 校验器、并发任务调度器、断点恢复与取消
│   │   ├── media/                        # 本地 FFmpeg 封装（合片、抽帧、音视频分离、静音切分、字幕烧录）
│   │   ├── mcp/                          # Phase 4 可选：本地 HTTP/MCP Bridge 暴露 Canvas Ops
│   │   └── commands/                     # 按领域拆分的 Tauri Command 入口
│   └── resources/
│       ├── templates/comfyui/            # 内置开箱即用 ComfyUI API 模板包（标注槽位）
│       └── skills/                       # 内置动漫风格/分镜/防跑偏守卫 Skill 包
└── sidecars/
    └── sd-worker/                        # 【可选】承接 Fengkejun/stable-diffusion 权重/脚本的轻量 FastAPI Worker
```

### 2.3 新增核心依赖清单

- **前端 (`frame-studio/package.json`)**：
  - `zustand`（状态分层与撤销/重做 Middleware）
  - `lucide-react`（统一专业创意软件图标体系）
  - `@radix-ui/react-dialog`、`@radix-ui/react-tabs`、`@radix-ui/react-popover`、`@radix-ui/react-dropdown-menu`、`@radix-ui/react-slider`（无障碍浮层/右键菜单/调参原语）
  - Phase 6 新增：`three`、`@types/three`（3D 导演台，建议原生 Three.js + React 薄封装，避免 React 19 peer 冲突）
- **后端 (`frame-studio/src-tauri/Cargo.toml`)**：
  - `reqwest` 新增 features：`multipart`、`stream`（用于 `/upload/image` 与大文件下载）
  - `tokio-tungstenite`（ComfyUI `/ws` WebSocket 实时进度与二进制预览帧）
  - `futures-util`（WebSocket 异步流拆分）
  - `sha2`（本地资产 SHA-256 内容寻址去重）
  - `image`（快速生成 WebP/JPEG 缩略图与服务端宫格切分）
  - `zip`（Skill 风格包与项目完整打包导入导出）
- **安全边界更新 (`tauri.conf.json`)**：
  - 注册 Tauri 自定义 URI 协议 `media://localhost/<asset_id>`（仅读取应用数据目录下 `assets/` 内的白名单哈希文件，禁止路径穿越），CSP 中 `img-src` / `media-src` 增加 `media: http://media.localhost`。
  - ComfyUI 地址默认仍为本机回环 `http://127.0.0.1:8188`；在设置中新增「允许连接局域网/云端 ComfyUI」显式开关（勾选后允许 HTTPS 或私有网段 HTTP + 可选认证 Header 存入 Keyring/DPAPI）。

---

## 3. 核心领域模型、多端口图系统与数据库 Schema

### 3.1 多输入具名端口系统（打破当前单输入限制）

当前 [types.rs](file:///c:/Users/Mr.J/MyProfile/AiVideoWorkflow/frame-studio/src-tauri/src/workflow/types.rs#L181-L183) 限制每个节点只能连 1 个上游输入（`*d > 1` 报错），**必须在 Phase 0 彻底解除该限制**，升级为具名类型端口（Typed Named Ports）：

```typescript
export type PortDataType =
  | 'text' // 创意需求、提示词、旁白
  | 'story' // 结构化剧本（标题、梗概、章节、角色表）
  | 'storyboard' // 结构化分镜表（shots[]）
  | 'character' // 角色引用（characterId + stateId + anchorAssetIds + visualDna + lora + voice）
  | 'image' // 图像资产引用（assetId + versionId）
  | 'video' // 视频资产引用
  | 'audio' // 音频/音色资产引用
  | 'style' // 风格/特效 Skill 引用（promptRules + negative + loraStack + palette）
  | 'pose3d' // 3D 导演台导出的深度/线稿/骨骼/运镜参考
  | 'any'

export interface WorkflowEdgeV2 {
  id: string
  source: string
  sourceHandle: string // 具名输出端口，如 "image_out" | "char_out"
  target: string
  targetHandle: string // 具名输入端口，如 "char_refs" | "start_frame" | "end_frame" | "style_in"
  dataType: PortDataType
}
```

**端口连接规则**：

- 单值端口（如 `start_frame`、`end_frame`、`story_in`）：最多连 1 条边，新连线自动替换旧连线。
- 多值集合端口（如 `char_refs` 多角色引用、`image_refs` 多图参考、`style_in` 多风格叠加）：允许连接最多 8 条上游边，并按连线顺序编号（`@char_1`, `@char_2`, `@ref_1`...）。
- **环路检测**：仍采用 Kahn 拓扑排序，严格禁止任何环路；局部执行允许仅跑选中节点及其上游缺失/过期（`stale`）依赖。

### 3.2 核心节点类型全集（10 种节点）

| 节点 `kind`   | 类别         | 输入端口（具名）                                                                                                            | 输出端口                                                  | 核心用途                                                               |
| ------------- | ------------ | --------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------- | ---------------------------------------------------------------------- |
| `brief`       | 文本         | 无                                                                                                                          | `text_out`                                                | 创作需求、世界观与风格意图输入                                         |
| `story`       | Agent        | `text_in`, `char_refs[]`, `style_in`                                                                                        | `story_out`, `text_out`                                   | 故事编剧 Agent（确保剧情紧扣已绑定角色性格与设定）                     |
| `storyboard`  | Agent        | `story_in`, `char_refs[]`, `style_in`                                                                                       | `storyboard_out`                                          | 分镜导演 Agent（输出含角色ID、运镜、首帧/视频提示词、对白的镜头表）    |
| `prompt`      | 文本/Agent   | `text_in`, `story_in`, `storyboard_in`, `style_in`, `char_refs[]`                                                           | `text_out`                                                | 提示词优化与防跑偏编译节点（支持导演台结构化格式化）                   |
| `character`   | 主体锚点     | `text_in`(可选), `image_in`(参考图)                                                                                         | `char_out`, `image_out`(三视图/标准照), `audio_out`(音色) | 绑定角色造型室中的角色及指定状态（如「红禅·战损版」）                  |
| `style`       | 风格/特效    | 无                                                                                                                          | `style_out`                                               | 绑定风格库 / 特效库 Skill / 多 LoRA 栈 / 配色方案                      |
| `image_gen`   | ComfyUI 生图 | `text_in`, `char_refs[]`, `image_refs[]`, `style_in`, `pose3d_in`                                                           | `image_out`                                               | 文生图 / 图生图 / 角色锁脸出图 / 局部重绘 / 多宫格分镜图 / 角色三视图  |
| `video_gen`   | ComfyUI 视频 | `text_in`, `start_frame`, `end_frame`, `char_refs[]`, `image_refs[]`, `video_in`(续拍), `audio_in`, `style_in`, `pose3d_in` | `video_out`                                               | 首帧/首尾帧/素材参考/无限续拍/文生视频（Wan2.1/LTX2/MiniMax等模板）    |
| `audio_gen`   | 音频/配音    | `text_in`(台词/歌词), `char_refs[]`(取音色), `audio_in`(克隆参考)                                                           | `audio_out`                                               | 角色配音 TTS、声音克隆、AI 配乐、音效生成（CosyVoice/Kokoro/ACE-Step） |
| `director_3d` | 3D 预演 (P2) | `image_in`(360°全景/参考), `char_refs[]`                                                                                    | `pose3d_out`, `image_out`, `video_out`                    | 3D 场景摆拍、人偶姿势、机位轨迹与线稿/深度导出                         |
| `group`       | 画布编组     | 暴露的虚拟输入端口                                                                                                          | 暴露的虚拟输出端口                                        | `Ctrl+G` 编组容器，可一键保存至「我的工具箱」成为可复用宏模板          |

### 3.3 SQLite 数据库 Schema 迁移（v3 → v6，向后兼容）

现有 [storage.rs](file:///c:/Users/Mr.J/MyProfile/AiVideoWorkflow/frame-studio/src-tauri/src/workflow/storage.rs) 为 `PRAGMA user_version=3`，须通过幂等迁移函数逐版本升级，**绝不破坏已有 `workflows` / `providers` / `protected_secrets` 数据**：

```sql
-- Migration v4: 统一项目、角色圣经、不可变资产库
CREATE TABLE IF NOT EXISTS projects (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    mode TEXT NOT NULL DEFAULT 'canvas',       -- 'wizard' | 'canvas'
    active_workflow_id TEXT NOT NULL,
    story_bible_json TEXT NOT NULL DEFAULT '{}', -- 世界观、全局画风、默认分辨率/画幅
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS characters (
    id TEXT PRIMARY KEY,
    project_id TEXT,                           -- NULL 表示全局跨项目角色库
    name TEXT NOT NULL,
    tags_json TEXT NOT NULL DEFAULT '{}',      -- {gender, ageGroup, culture, era, bodyType, hairColor}
    visual_dna TEXT NOT NULL DEFAULT '',       -- 核心正向不可变视觉描述词
    negative_dna TEXT NOT NULL DEFAULT '',     -- 角色专属负面防漂移词
    lora_config_json TEXT NOT NULL DEFAULT '[]', -- [{name, weight, triggerWords}]
    voice_config_json TEXT NOT NULL DEFAULT '{}', -- {engine, voiceId, refAudioAssetId, speed, emotion}
    default_state_id TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS character_states (
    id TEXT PRIMARY KEY,
    character_id TEXT NOT NULL REFERENCES characters(id) ON DELETE CASCADE,
    name TEXT NOT NULL,                        -- 如 "默认造型" / "战损版" / "少年期"
    outfit_prompt TEXT NOT NULL DEFAULT '',
    face_traits_json TEXT NOT NULL DEFAULT '{}',
    body_traits_json TEXT NOT NULL DEFAULT '{}',
    primary_asset_id TEXT,                     -- 标准半身/全身锚点图
    turnaround_asset_id TEXT,                  -- 三视图资产 ID
    expression_grid_asset_id TEXT,             -- 表情九宫格资产 ID
    face_anchor_asset_id TEXT,                 -- 纯净人脸特写（供 IP-Adapter/PuLID）
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS assets (
    id TEXT PRIMARY KEY,
    project_id TEXT,
    kind TEXT NOT NULL,                        -- 'image' | 'video' | 'audio' | 'pose3d' | 'subtitle'
    category TEXT NOT NULL DEFAULT 'other',    -- 'character' | 'scene' | 'prop' | 'vfx' | 'shot' | 'other'
    sha256 TEXT NOT NULL,
    rel_path TEXT NOT NULL,                    -- 相对 app_data_dir/assets/ 的路径
    thumb_rel_path TEXT,
    mime_type TEXT NOT NULL,
    byte_size INTEGER NOT NULL,
    width INTEGER,
    height INTEGER,
    duration_ms INTEGER,
    rating INTEGER NOT NULL DEFAULT 0,         -- 0-5 星
    is_favorite INTEGER NOT NULL DEFAULT 0,
    tags_json TEXT NOT NULL DEFAULT '[]',
    metadata_json TEXT NOT NULL DEFAULT '{}',  -- 生成参数、Seed、Prompt、来源 NodeID/JobID 血缘
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_assets_project_kind ON assets(project_id, kind, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_assets_sha256 ON assets(sha256);

-- Migration v5: 多模板 ComfyUI 注册表、统一任务队列、Skill 库、工具箱宏
CREATE TABLE IF NOT EXISTS comfy_templates (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    category TEXT NOT NULL,                    -- 'txt2img' | 'char_turnaround' | 'char_locked_img' | 'inpaint' | 'upscale' | 'i2v' | 'flf2v' | 'ref2v' | 'tts' | 'music'
    engine_kind TEXT NOT NULL DEFAULT 'comfyui', -- 'comfyui' | 'sd_worker'
    vram_tier TEXT NOT NULL DEFAULT '12gb',    -- '8gb' | '12gb' | '24gb' | '48gb'
    slots_schema_json TEXT NOT NULL,           -- 自动解析的槽位定义数组
    workflow_json TEXT NOT NULL,
    is_builtin INTEGER NOT NULL DEFAULT 0,
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS jobs (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL,
    workflow_id TEXT NOT NULL,
    node_id TEXT,
    shot_id TEXT,
    kind TEXT NOT NULL,                        -- 'llm' | 'comfy_image' | 'comfy_video' | 'comfy_audio' | 'ffmpeg' | 'vlm_qa'
    external_id TEXT,                          -- 如 ComfyUI prompt_id
    status TEXT NOT NULL,                      -- 'queued' | 'running' | 'succeeded' | 'failed' | 'cancelled' | 'unknown'
    progress REAL NOT NULL DEFAULT 0.0,        -- 0.0 ~ 1.0
    stage_message TEXT NOT NULL DEFAULT '',
    input_snapshot_json TEXT NOT NULL,
    output_asset_ids_json TEXT NOT NULL DEFAULT '[]',
    error_message TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    finished_at INTEGER
);
CREATE INDEX IF NOT EXISTS idx_jobs_project_status ON jobs(project_id, status, updated_at DESC);

CREATE TABLE IF NOT EXISTS skills (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    kind TEXT NOT NULL,                        -- 'style' | 'vfx' | 'prompt_guard' | 'agent_storyboard' | 'agent_script'
    category TEXT NOT NULL,
    cover_asset_id TEXT,
    manifest_json TEXT NOT NULL,               -- 完整规则、参考图、可变/不可变约束、偏差修复、LoRA 绑定
    is_favorite INTEGER NOT NULL DEFAULT 0,
    is_builtin INTEGER NOT NULL DEFAULT 0,
    last_used_at INTEGER,
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS toolbox_macros (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    subgraph_json TEXT NOT NULL,               -- 序列化的节点组、内部边、暴露端口
    created_at INTEGER NOT NULL
);

-- Migration v6: Agent 会话与非线性剪辑时间线
CREATE TABLE IF NOT EXISTS agent_sessions (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL,
    title TEXT NOT NULL,
    messages_json TEXT NOT NULL DEFAULT '[]',
    tool_logs_json TEXT NOT NULL DEFAULT '[]',
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS timelines (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL UNIQUE,
    fps INTEGER NOT NULL DEFAULT 24,
    width INTEGER NOT NULL DEFAULT 1920,
    height INTEGER NOT NULL DEFAULT 1080,
    tracks_json TEXT NOT NULL DEFAULT '[]',    -- 视频/配音/音效/BGM/字幕多轨 Clips
    updated_at INTEGER NOT NULL
);
```

---

## 4. 核心子系统技术规范

### 4.1 角色造型室与「四重防跑偏」一致性引擎（最核心痛点）

用户明确提出**「能够生成我想要的角色，让 AI 生成故事情节主线的同时，能够按照设定的角色确保不会跑偏」**。本重构设计 4 道防线协同保障一致性：

```mermaid
flowchart LR
    CB["角色圣经 Character Bible\n(Visual DNA + 负面约束 + 状态)"] --> L1["防线 1 · 文本编译层\n强制注入角色规范词 + 剧本一致性上下文 + 防混淆守卫"]
    Anchor["角色视觉锚点\n(纯净人脸特写 + 三视图 + 表情九宫格)"] --> L2["防线 2 · 图像锚点层\n自动上传 ComfyUI /upload/image\n绑定 @char_face / @char_turnaround\n(IP-Adapter / PuLID / Flux Redux / Ref2V)"]
    Lora["角色/风格 LoRA 栈\n(模型名 + 权重 + 触发词)"] --> L3["防线 3 · 权重注入层\n动态填充 ComfyUI @lora_N 节点参数"]
    L1 & L2 & L3 --> Comfy["ComfyUI 生成首帧/分镜/视频"]
    Comfy --> L4["防线 4 · Agent VLM 质检层 (可选)\n对比生成图与角色标准照\n不达标则自动给出修正提示词或重绘"]
```

1. **角色造型室 UI（对标 ComfyReel 角色造型室）**：
   - **3 种建角路径**：① 文生角色（输入一句话 → LLM 补全角色圣经 + ComfyUI 出定妆照）；② 上传参考图（VLM 反推外貌特征 + 提取人脸锚点）；③ 克隆已有角色并衍生新状态/年龄版本。
   - **5 页签造型编辑**：`脸部精修`、`脸部与身体特征`、`身材塑形`、`服装造型`、`音色音调`（支持 20+ 预设或上传参考音频进行 CosyVoice/IndexTTS 声音克隆）。
   - **一键锚点资产包**：点击「生成一致性资产包」自动触发 2 个 ComfyUI 模板生成：`角色三视图（正/侧/背）` + `表情九宫格（喜怒哀乐惊等）`，并自动调用本地宫格切分存入 `character_states`。
2. **剧本与分镜层的防跑偏约束**：
   - 故事编剧与分镜导演 Agent 在运行时，Rust 端会自动把已连接 `character` 节点的完整 JSON（含不可变外观特征、服装状态、口癖/性格、禁改项）注入 System Prompt，并强制要求每个分镜 `shot.characterRefs[]` 必须引用真实的 `characterId + stateId`，**禁止 Agent 自行捏造新主角或篡改发色/瞳色/服装**。
3. **多人同框防混淆（`两人不混淆`）**：
   - 当分镜包含 ≥2 个角色时，编译器自动分配 `@char_1_face`、`@char_2_face` 槽位，并在 Prompt 中生成空间位置绑定描述（如「画面左侧为角色A…，画面右侧为角色B…」），同时注入 `两人不混淆` 提示词守卫。

### 4.2 ComfyUI 深度引擎与动态模板槽位协议

彻底重构现有 [comfyui.rs](file:///c:/Users/Mr.J/MyProfile/AiVideoWorkflow/frame-studio/src-tauri/src/workflow/comfyui.rs)，拆分为 `src-tauri/src/comfyui/`：

1. **统一槽位标注协议**（同时兼容 ComfyReel `@tag` 与现有 `{{slot}}` 语法）：
   用户在 ComfyUI 导出的 API JSON 中，既可以在节点 `_meta.title` 标注 `@prompt`、`@char_face_1`，也可以在输入值中写 `{{prompt}}`。解析器自动扫描生成 `slots_schema_json`：

   | 标准槽位名                        | 类型             | 映射来源                                                               |
   | --------------------------------- | ---------------- | ---------------------------------------------------------------------- |
   | `prompt` / `@prompt`              | `string`         | 经防跑偏编译器合成的最终正向提示词                                     |
   | `negative_prompt` / `@negative`   | `string`         | 合并角色负面词 + 风格负面词 + 质量守卫                                 |
   | `seed` / `@seed`                  | `integer`        | 节点 Seed（`-1` 自动生成可复现随机正整数并回写任务记录）               |
   | `width`, `height` / `@size`       | `integer`        | 节点画幅与分辨率（1K/2K/4K 或 480P/720P/1080P）                        |
   | `frames`, `fps` / `@frames`       | `integer`        | 视频时长与帧率换算                                                     |
   | `image_ref_1..4` / `@image`       | `asset_image`    | 自动先 `POST /upload/image` 上传本地资产文件，再将返回 `name` 写入节点 |
   | `char_face_1..2` / `@char_face`   | `asset_image`    | 自动上传绑定角色的 `face_anchor_asset_id`                              |
   | `char_sheet_1..2` / `@char_sheet` | `asset_image`    | 自动上传绑定角色的 `turnaround_asset_id`（三视图）                     |
   | `start_frame`, `end_frame`        | `asset_image`    | 视频节点首尾帧                                                         |
   | `mask_image` / `@mask`            | `asset_image`    | 遮罩涂抹重绘弹窗导出的 Alpha Mask                                      |
   | `pose_image` / `pose_video`       | `asset`          | 3D 导演台或参考视频导出的深度/骨骼/线稿图                              |
   | `audio_ref` / `@audio`            | `asset_audio`    | 角色克隆参考音色或对白音轨                                             |
   | `lora_1_name`, `lora_1_weight`    | `string`/`float` | 角色 LoRA + 风格 LoRA 栈自动填入                                       |

2. **WebSocket 实时执行监控（`comfyui/ws.rs`）**：
   - 应用连接 ComfyUI 时建立单长连接 `ws://<host>/ws?clientId=<app_uuid>`（断线指数退避重连）。
   - 解析 `status`、`execution_start`、`executing`、`progress`（`value/max`）、`executed` 与二进制预览帧（`event type 1/2` JPEG/PNG），通过 Tauri Event `job:progress` 与 `job:preview` 实时推给前端画布节点，实现**节点内嵌实时去噪进度条与预览图**。
3. **环境模型自动发现（`GET /object_info`）**：
   - 读取本机 ComfyUI 已安装的 `CheckpointLoaderSimple`、`UNETLoader`、`LoraLoader`、`ControlNetLoader` 及已装自定义节点清单；在导入/选用模板前做**预检**，若缺少自定义节点或权重，给出清晰的缺失清单与官方下载指引。
4. **产物自动回流（`GET /view`）**：
   - 监听到 `executed` 或 `/history/{prompt_id}` 完成后，Rust 自动下载所有 `images`/`videos`/`gifs`/`audio` 产物，计算 SHA-256 存入本地 `assets/` 目录、生成缩略图、写入 SQLite `assets` 表与血缘 `metadata_json`，并更新对应画布节点与任务状态。

### 4.3 无限画布交互、影视指导栏与节点编辑工具

为避免重蹈 `infinite-canvas` 195KB 单文件巨石的覆辙，画布按以下严格职责拆分：

1. **画布视觉与快捷体验**：
   - **空画布 5 卡片启动器**：`文生图`、`图片精修与分镜`、`视频生成（导演台）`、`音频与配音`、`3D 导演台（Phase 6）` + 双击画布空白处弹出节点搜索菜单。
   - **左下悬浮 Dock**：`+ 添加节点`（带实时过滤 + 上传/历史/角色库快捷导入）、`资产管理`（左抽屉）、`素材库`（风格库/特效库/工具箱）、`角色造型室`（全屏弹窗）、`生成历史`、`ComfyUI 引擎状态灯`。
   - **右下控制区**：`快捷键速查表`、`自动排版`、`小地图开关`、`缩放比例菜单`（25%–200% / 适应画布）。
   - **画布编组与工具箱宏**：框选多个节点按 `Ctrl+G` 创建 `group` 容器；支持右键「保存为我的工具箱宏」，将内部子图及外部连线口持久化到 `toolbox_macros`，后续一键拖入复用。
2. **选中节点下方悬浮 Composer（5 段式「影视指导」）**：
   - 图像/视频节点选中时在节点下方展开精简悬浮编辑栏：
     - **模型与模板选择**（自动关联 ComfyUI 模板库 + 多 LoRA 叠加器）
     - **影视指导条**：`风格`、`配色`（16 套内置电影配色 + 自定义）、`构图`（13 种构图规则）、`相机`（机身/镜头/焦段/光圈 4 轮选择器）、`运镜与节奏`（视频专属：20 种运镜 + 9 种剪辑节奏 + 多镜头时间片段编辑器）
     - **规格胶囊**：画幅（16:9 / 9:16 / 21:9 / 1:1 等）、分辨率、时长/张数、`提示词库与防跑偏守卫`、`一键整理为导演台格式`、`高级设置（Seed/负面词/CFG/Steps）`
3. **上下文顶部工具栏（聚焦单节点触发）**：
   - **图像节点工具**：`宫格切分（4/9/25格自动拆为子图节点）`、`局部重绘（Mask画笔弹窗）`、`高清放大`、`多角度/三视图衍生`、`反推提示词（VLM）`、`裁剪/旋转`、`设为角色锚点`、`全屏对比`、`导出`。
   - **视频节点工具**：`首尾帧续拍`、`高清/补帧`、`抽帧为图像节点`、`音视频分离`、`发送到剪辑时间线`。
   - **音频节点工具**：`截取`、`变速（保音调）`、`静音智能切分`、`存为角色音色`。

### 4.4 AI 动漫导演 Agent 与原子 Canvas Ops / MCP 协议

参考 `Fengkejun/infinite-canvas/canvas-agent` 的设计精髓，把画布操作抽象为**可撤销、可校验的事务型操作集（Atomic Canvas Ops）**，让内置导演 Agent 与外部 AI 编程助手（如 Codex/Claude Code）共享同一套控制平面：

```typescript
// 供导演 Agent Tool Calling 与可选本地 MCP Server 共同调用的核心工具集
type DirectorAgentTool =
  | 'project_get_context' // 获取剧本大纲、绑定角色圣经、当前画布摘要
  | 'character_search_or_create' // 检索角色库或起草新角色圣经（需用户确认或直接入库）
  | 'character_generate_anchors' // 触发角色三视图与表情九宫格工作流
  | 'skill_search_and_load' // 检索并加载本地风格/分镜/防跑偏 Skill 规则
  | 'director_format_script' // 将灵感整理为标准导演台结构化剧本与分镜
  | 'canvas_get_state' // 读取当前画布节点、连线、状态与产物摘要
  | 'canvas_apply_ops' // 批量原子操作：add_node / update_node / connect / remove / group / auto_layout
  | 'canvas_undo_last_batch' // 一键回滚 Agent 上一次画布变更
  | 'pipeline_build_anime_flow' // 一键编排「角色锚点 + 风格 + 分镜首帧批量生图 + 逐镜头生视频 + 配音」完整子图
  | 'job_queue_nodes' // 按拓扑顺序提交选中节点或全部分镜到 ComfyUI 执行
  | 'consistency_audit_shot' // 调用 VLM 核查已生成分镜图是否偏离角色设定，输出偏差与修复建议
```

**人机协同审批机制（Safety & Cost Gate）**：

- 编剧、拆镜、画布排版与连线等轻量操作可自动执行并支持一键撤销（`canvas_undo_last_batch`）。
- 涉及大批量 GPU 渲染（如一次性提交 12 个镜头视频）或云端付费 API 调用前，Agent 输出**执行计划卡片**（含节点数、预计显存/耗时），用户点击「批准执行」后才入队。

---

## 5. 分阶段 Agent 可执行开发路线图（Phase 0 → Phase 6）

> [!TIP]
> **给执行 Agent 的说明**：每个任务卡均为**独立可提交的垂直切片**。每次只领 1 个任务卡，严禁跨阶段修改无关代码；完成后必须运行该卡列出的「验证命令」，全部绿色通过后再进入下一张卡。

---

### Phase 0：架构基建、多端口图模型与本地资产存储（预计 1–2 周）

**阶段目标**：完成底层数据结构、SQLite 迁移、Zustand 分层、多输入具名端口 DAG 与本地内容寻址资产库，保证现有文本编剧/分镜功能 100% 回归通过。

#### Task `P0-T1`：SQLite Schema 迁移 v3 → v4/v5/v6 与模块化 DAO 拆分

- **范围**：将单体 [storage.rs](file:///c:/Users/Mr.J/MyProfile/AiVideoWorkflow/frame-studio/src-tauri/src/workflow/storage.rs) 拆分为 `src-tauri/src/db/{mod.rs, migrations.rs, projects.rs, characters.rs, assets.rs, templates.rs, jobs.rs, skills.rs, timelines.rs}`。
- **要求**：
  - 实现幂等迁移：从现有 `user_version=3` 自动平滑升级至 `user_version=6`，已有 `workflows` 记录自动创建对应的默认 `projects` 条目。
  - 保留崩溃恢复逻辑：启动时将残留 `running` 的文本/无外部 ID 任务标为 `unknown`，有 `external_id` 的 ComfyUI 任务标为 `queued` 等待重新拉取状态。
- **验收标准 & 验证**：
  - 单元测试覆盖：空库初始化、v3 老库升级不丢数据、外键级联删除。
  - 运行：`cargo test --manifest-path frame-studio/src-tauri/Cargo.toml` & `npm run desktop:lint`。

#### Task `P0-T2`：本地内容寻址资产存储与 `media://` 自定义协议

- **范围**：新增 `src-tauri/src/assets/mod.rs`，在 `lib.rs` 注册 `register_uri_scheme_protocol("media", ...)`，更新 `tauri.conf.json` CSP。
- **要求**：
  - 提供命令：`import_local_asset`、`list_assets`、`update_asset_meta`（星标/评分/分类/标签）、`delete_asset`、`get_asset_bytes_or_url`。
  - 文件按 SHA-256 存入 `<app_data_dir>/assets/<aa>/<sha256>.<ext>`，图片自动用 `image` crate 生成最大边 512px 的缩略图。
  - `media://` 协议严格校验 Asset ID 格式（仅 UUID/Hex），禁止任何 `..` 或任意路径读取，支持 HTTP Range 请求以支持 `<video>`/`<audio>` 拖拽播放。
- **验收标准 & 验证**：
  - 单元测试覆盖路径穿越拦截、SHA-256 重复文件去重、缩略图生成、Range 分片返回。
  - 运行：`cargo test` & `npm run desktop:check`。

#### Task `P0-T3`：多输入具名端口图模型与 DAG 校验器升级（Schema v2）

- **范围**：改造 `src-tauri/src/workflow/types.rs` 与 `src/shared/schemas/workflow.ts`（取代旧 `model.ts` 中的单输入校验）。
- **要求**：
  - 升级 `schemaVersion: 2`（兼容读取 v1 工作流并自动迁移边为默认 `output -> input`）。
  - 解除 `*d > 1` 限制，引入具名端口定义表（`PortSpec { id, dataType, multiple, maxConnections }`），校验端口类型兼容、单值端口唯一性、多值端口上限（≤8）与无环路（Kahn 算法）。
  - 节点配置 `config` 改为按 `kind` 区分的 Tagged Union（前端 Zod `discriminatedUnion` + Rust `#[serde(tag = "kind")]`）。
- **验收标准 & 验证**：
  - Rust + TS 双向对齐单测：v1→v2 兼容迁移、多角色连入同一生图节点合法、非法类型连接与环路拒绝。
  - 运行：`npm run check` & `cargo test`。

#### Task `P0-T4`：前端 Zustand 分层 Store 搭建与 `useWorkflow` 迁移

- **范围**：安装 `zustand`、`lucide-react`、`@radix-ui/react-*`，创建 `src/stores/` 下核心 Store（`useProjectStore`、`useCanvasStore`、`useAssetStore`、`useJobStore`）。
- **要求**：
  - 将现有 [useWorkflow.ts](file:///c:/Users/Mr.J/MyProfile/AiVideoWorkflow/frame-studio/src/features/workflow/useWorkflow.ts) 的图编辑、撤销/重做、自动保存逻辑平滑迁移至 `useCanvasStore`（含清晰命令式 Action，供后续 Agent Ops 直接调用）。
  - 保证浏览器预览模式降级逻辑不变（不伪造原生调用成功）。
- **验收标准 & 验证**：
  - 现有 Playwright 冒烟测试全部通过，无 TypeScript/ESLint 警告。
  - 运行：`npm run check && npm test`。

---

### Phase 1：ComfyUI 深度引擎、动态模板槽位与统一任务调度（预计 1–2 周）

**阶段目标**：把 ComfyUI 从“玩具级字符串替换”升级为“工业级实时渲染引擎”，并预留 `sd-worker` 可选适配抽象。

#### Task `P1-T1`：ComfyUI 模板槽位协议与内置动漫工作流模板库

- **范围**：新建 `src-tauri/src/comfyui/template.rs` 与 `src-tauri/resources/templates/comfyui/*.json`。
- **要求**：
  - 实现双向槽位扫描器：同时识别 `_meta.title` 中的 `@prompt`/`@char_face`/`@start_frame` 标签和字段值中的 `{{slot}}` 占位符，自动生成可视化参数 Schema。
  - 内置 6 套可编辑示例模板骨架（标明模型依赖与显存档位 8GB/12GB/24GB）：
    1. `anime_txt2img_base.json`（动漫文生图）
    2. `char_turnaround_sheet.json`（角色三视图）
    3. `char_locked_keyframe.json`（角色锚点锁脸分镜首帧）
    4. `image_inpaint_mask.json`（遮罩局部重绘）
    5. `wan_i2v_shot.json`（首帧/首尾帧图生视频）
    6. `local_tts_cosyvoice.json`（角色配音/克隆）
  - 模板增删改查 Tauri Commands（`list_comfy_templates`, `save_comfy_template`, `parse_comfy_template_slots`, `delete_comfy_template`）。
- **验收标准 & 验证**：
  - 单测验证 `@tag` 与 `{{slot}}` 混合替换、类型安全（数字槽位不转成字符串）、缺失必填槽位报错。

#### Task `P1-T2`：ComfyUI HTTP 全链路（模型发现、参考图上传、输出自动入库）

- **范围**：新建 `src-tauri/src/comfyui/client.rs` 与 `src-tauri/src/engines/mod.rs`。
- **要求**：
  - 实现 `GET /object_info`（提取 Checkpoints / UNETs / LoRAs / VAEs / 节点类名清单并缓存）、`POST /upload/image`（multipart 上传本地 `assets/` 文件并返回 ComfyUI 文件名）、`POST /prompt`、`POST /interrupt`、`GET /history/{id}`、`GET /view`（流式下载并自动写入 Phase 0 的本地 `assets` 表）。
  - 远程 ComfyUI 显式开关：默认仅允许本机回环；在设置开启 `comfyui.allow_remote=true` 时允许局域网 HTTP 或 HTTPS + 可选鉴权 Token（走 Keyring/DPAPI）。
  - 定义 `MediaBackend` Trait，为 `ComfyUiBackend` 和可选的 `SdWorkerBackend`（对接 `Fengkejun/stable-diffusion` 衍生 FastAPI Worker）提供统一提交/查询/取消接口。
- **验收标准 & 验证**：
  - 使用本地 Mock HTTP Server 编写集成测试：验证图片上传 → 模板编译提交 → 历史解析 → 产物下载落盘为本地 Asset。

#### Task `P1-T3`：ComfyUI WebSocket 实时进度与潜空间预览推送

- **范围**：新建 `src-tauri/src/comfyui/ws.rs` 与 `src-tauri/src/workflow/scheduler.rs`。
- **要求**：
  - 维护带 `client_id` 的后台 WebSocket 任务，自动指数退避重连。
  - 将 `progress`、`executing`、完成事件及二进制预览帧（转 Base64 data URL 限频 ≤3fps）通过 Tauri Event (`job:updated`, `job:preview`) 推送给前端 `useJobStore`。
  - 实现统一任务队列管理命令：`queue_node_job`、`cancel_job`、`list_project_jobs`、`retry_job`。
- **验收标准 & 验证**：
  - 模拟 WS 消息流单元测试；真实连接本地 ComfyUI（如已启动）或 Mock WS 验证进度条实时跳动与取消生效。

#### Task `P1-T4`：升级连接与模板管理中心 UI（`features/connections/`）

- **范围**：重构 [ConnectionsPage.tsx](file:///c:/Users/Mr.J/MyProfile/AiVideoWorkflow/frame-studio/src/features/workflow/ConnectionsPage.tsx) 为 3 页签管理中心：`大语言/视觉模型`、`ComfyUI 引擎与模板库`、`硬件评估与可选 SD Worker`。
- **要求**：
  - 显示 ComfyUI 实时状态、已发现的本地模型/LoRA 列表、模板缺失节点诊断、支持拖拽导入 ComfyUI API JSON 并自动高亮识别出的槽位。
- **验收标准 & 验证**：
  - `npm run check && npm test` 通过；Playwright 验证模板导入与槽位可视化展示。

---

### Phase 2：ComfyReel 级无限画布重构与多模态节点（预计 2–3 周）

**阶段目标**：全面升级画布视觉与交互体验，上线图像/视频/音频/风格/编组节点、5 段式「影视指导」栏、图片编辑工具弹窗与资产抽屉。

#### Task `P2-T1`：无限画布视觉外壳、空态 5 卡片与悬浮工具栏

- **范围**：新建 `src/features/canvas/`（`CanvasPage.tsx`, `EmptyStarterGrid.tsx`, `FloatingDock.tsx`, `CanvasControls.tsx`, `ContextMenu.tsx`）。
- **要求**：
  - 全屏画布布局（暗色默认 + 浅色适配），空白画布展示 5 张快捷入口卡片。
  - 左下悬浮 Dock：`+ 添加节点`（带模糊搜索）、`资产管理`、`素材库`、`角色造型室`、`生成历史`、`引擎状态灯`。
  - 支持双击画布快速建节点、右键菜单、拖出连线松手弹出兼容下游节点推荐菜单。
  - 严格限制单文件行数 ≤ 400 行，禁止出现巨石组件。
- **验收标准 & 验证**：
  - Playwright E2E 验证空态创建、双击建节点、拖拽连线、快捷键弹窗、小地图与缩放。

#### Task `P2-T2`：多模态画布节点与选中悬浮 Composer（含 5 段式「影视指导」）

- **范围**：`src/features/canvas/nodes/*` 与 `src/features/canvas/composer/*`。
- **要求**：
  - 实现 `BriefNode`, `StoryNode`, `StoryboardNode`, `PromptNode`, `CharacterNode`, `StyleNode`, `ImageGenNode`, `VideoGenNode`, `AudioGenNode`, `GroupNode`。
  - 图像/视频/音频节点卡片内嵌实时缩略图/视频静音预览/音频波形条、实时去噪进度条与潜空间预览。
  - 选中生图/生视频节点时，底部弹出悬浮 Composer：
    - 模板选择 + 多 LoRA 栈选择器（从 ComfyUI 发现列表下拉选择 + 权重滑块）。
    - **5 段式影视指导**：`风格`、`配色`（16 预设+自定义）、`构图`（13 规则）、`相机`（机身/镜头/焦段/光圈）、`运镜与节奏`（20 运镜 + 9 节奏 + 多镜头分时段输入）。
    - 规格胶囊（画幅/分辨率/张数或时长/Seed/负面词）。
- **验收标准 & 验证**：
  - `npm run check`；Playwright 验证多端口连线（角色+风格+提示词同时连入 `ImageGenNode`）并正确触发参数保存。

#### Task `P2-T3`：节点顶部上下文工具栏与图片编辑套件（参考 `infinite-canvas`）

- **范围**：`src/features/canvas/toolbar/*` 与 `src/features/canvas/editors/*`，Rust 端补充 `split_grid_image` / `crop_image` 命令。
- **要求**：
  - **图像节点工具栏**：
    - `宫格切分`（支持 2×2 / 3×3 / 5×5，一键将多宫格分镜图拆成独立 Asset 并自动在画布展开为子图像节点或导入分镜表）。
    - `遮罩局部重绘`（Canvas 涂抹画笔/橡皮/羽化 → 导出 Alpha Mask 资产 → 提交 `inpaint` ComfyUI 模板）。
    - `高清放大`、`反推提示词`（调用已配置的 Vision LLM/VLM）、`裁剪旋转`、`全屏对比预览`、`下载导出`。
  - **视频节点工具栏**：`首尾帧续拍`（一键自动抽取尾帧连入新视频节点首帧）、`抽帧为图节点`、`发送到剪辑台`。
  - **音频节点工具栏**：`裁切`、`存为音色`。
- **验收标准 & 验证**：
  - 单测验证 Rust 宫格切分精准无黑边；Playwright 验证遮罩涂抹导出与节点衍生连线。

#### Task `P2-T4`：`Ctrl+G` 画布编组、我的工具箱宏与资产管理抽屉

- **范围**：`src/features/assets/{AssetDrawer.tsx, HistoryDrawer.tsx, ToolboxModal.tsx}`。
- **要求**：
  - 框选多节点按 `Ctrl+G` 生成 `GroupNode`；支持折叠、整体拖动、右键「保存到我的工具箱」。
  - 资产管理左抽屉：双 Tab（`画布节点` / `项目资产`）、搜索、星标、类型筛选、1–5 星评分、分类标签（角色/场景/道具/特效/镜头），支持从抽屉直接拖拽资产到画布生成对应节点。
- **验收标准 & 验证**：
  - Playwright E2E 验证编组 → 保存宏 → 新建画布拖出宏还原完整子图；验证资产筛选与拖入画布。

---

### Phase 3：角色造型室与「四重防跑偏」一致性引擎（预计 2 周）

**阶段目标**：彻底攻克 AI 动漫短视频的角色漂移问题，实现从建角、多状态造型、三视图/音色锚定到全流程强制锁定的闭环。

#### Task `P3-T1`：角色库与 5 页签「角色造型室」UI

- **范围**：`src/features/characters/{CharacterLibraryModal.tsx, CharacterStudioModal.tsx, CharacterCreateWizard.tsx}` + 对应 Rust CRUD Commands。
- **要求**：
  - 角色库支持多属性筛选（性别/年龄段/时代/体型/发色）、列表/网格视图、跨项目全局角色与当前项目角色切换。
  - **3 种建角路径**：文本描述生成、上传参考图（VLM 自动提取外观 DNA）、克隆现有角色。
  - **5 页签造型室**：`脸部精修`、`脸部与身体特征`、`身材塑形`、`服装造型`、`音色音调`（支持绑定本地参考音频或预设音色，点击试听）。
  - 支持同一角色创建多个 `character_states`（如「日常校服」「战斗觉醒」「童年版」），并在画布 `CharacterNode` 上自由切换状态。
- **验收标准 & 验证**：
  - CRUD 全链路单测 + Playwright E2E 验证建角 → 添加新服装状态 → 拖入画布绑定。

#### Task `P3-T2`：一键角色锚点资产包（三视图 + 表情九宫格 + 人脸锚点）

- **范围**：`src/features/characters/anchorPipeline.ts` + Rust 编排命令。
- **要求**：
  - 在角色造型室提供「一键生成一致性资产包」按钮：
    1. 提交 `char_turnaround_sheet` 模板生成标准三视图；
    2. 提交表情九宫格模板生成多表情参考，并可选切分；
    3. 自动裁剪/绑定纯净人脸特写作为 `face_anchor_asset_id`。
  - 所有锚点版本均可回滚或手工替换上传。
- **验收标准 & 验证**：
  - Mock ComfyUI 跑通三视图生成 → 自动回写 `character_states` 字段 → 画布 `CharacterNode` 实时刷新预览。

#### Task `P3-T3`：四重防跑偏编译管道（Anti-Drift Compiler）

- **范围**：`src-tauri/src/agent/compiler.rs`（核心纯函数引擎，便于 100% 单元测试覆盖）。
- **要求**：
  - **剧本/分镜层注入**：编译 Story/Storyboard LLM 请求时，自动把相连 `CharacterNode` 的角色 ID、不可变外观 DNA、服装状态、人物关系写入 System Context，并强制校验输出分镜的 `characterRefs` 合法。
  - **生图/生视频层编译**：当 `ImageGenNode` / `VideoGenNode` 连入 1–N 个 `CharacterNode` 与 `StyleNode` 时，按确定性顺序编译：
    1. 拼接正向词：`[主体视觉DNA] + [服装状态] + [镜头动作/构图/相机] + [风格词] + [自动追加的防跑偏守卫词]`；
    2. 拼接负面词：`[通用质量负面] + [各角色 negative_dna] + [风格负面]`；
    3. 映射槽位：自动绑定 `@char_face_1..2`、`@char_sheet_1..2`、`@lora_1..3`；
    4. 多角色同框（≥2 人）自动插入空间构图约束与 `两人不混淆` 守卫。
- **验收标准 & 验证**：
  - 编写 ≥15 个边界单元测试（单角色、双角色防混淆、状态切换、多 LoRA 权重叠加、无角色降级）。

#### Task `P3-T4`：VLM 角色一致性质检门禁（可选自动审核）

- **范围**：`src-tauri/src/llm/vision.rs` 与 `src/features/agent/ConsistencyBadge.tsx`。
- **要求**：
  - 对接支持图像的 OpenAI 兼容 / Ollama VLM（如 Qwen2.5-VL / GPT-4o / Gemini）。
  - 输入：`[角色标准锚点图, 生成的分镜帧, 角色视觉 DNA]` → 输出结构化 JSON：`{ score: 0-100, faceMatch, outfitMatch, hairMatch, issues[], suggestedPromptFix }`。
  - 低于阈值（默认 75 分）时在画布节点标黄提醒，提供「一键应用修复词重绘」按钮。
- **验收标准 & 验证**：
  - Mock VLM 响应单测覆盖高分通过、低分告警与一键重绘参数回填。

---

### Phase 4：AI 动漫导演 Agent、Skill 风格库与 MCP 桥接（预计 2 周）

**阶段目标**：上线真正能“读懂角色、会写故事、会操作画布、会调用 Skill”的 AI 导演 Agent，以及 5 步引导式制片模式。

#### Task `P4-T1`：原子 Canvas Ops 引擎（移植 `infinite-canvas` 核心操作模型）

- **范围**：`src/features/canvas/ops/{schema.ts, executor.ts}`。
- **要求**：
  - 用 Zod 定义事务型批量操作 `CanvasOp[]`（`addNode`, `updateNodeConfig`, `removeNode`, `connect`, `disconnect`, `createGroup`, `autoLayout`, `selectNodes`, `focusNode`）。
  - 执行前全量 dry-run 校验（端口兼容性 + 无环路），失败时整批回滚；成功时压入单个 Undo 快照，支持一键撤销 Agent 的整轮改动。
- **验收标准 & 验证**：
  - 单元测试覆盖批量建图、错误原子回滚、撤销/重做幂等性。

#### Task `P4-T2`：内置 AI 动漫导演 Agent（对话 + Tool Calling + 导演台格式）

- **范围**：`src-tauri/src/agent/{runtime.rs, tools.rs}` 与 `src/features/agent/DirectorPanel.tsx`。
- **要求**：
  - 支持 OpenAI Function Calling / Tool Calling 协议（并对不支持原生 Tool Calling 的本地 Ollama 模型提供 JSON-ReAct 降级解析）。
  - 实现 4.4 节定义的 11 个导演工具，重点实现 `pipeline_build_anime_flow`（根据已确认分镜，自动在画布排版生成：角色锚点列 → 风格节点 → 逐镜头 `ImageGenNode` → 逐镜头 `VideoGenNode` → 逐镜头 `AudioGenNode`，并自动连好所有防跑偏端口）。
  - 支持「整理成导演台格式」（`subject_definitions`, `shots`, `overall_soundscape`, `non_diegetic_music`）。
  - 涉及提交 GPU/云端渲染任务前，展示审批卡片等待用户确认。
- **验收标准 & 验证**：
  - 集成测试：模拟用户指令「用红禅和霜刃做一个 3 镜头雨夜对决动漫短片」→ 验证 Agent 自动产出符合角色设定的剧本、分镜并在画布正确搭建出所有带防跑偏连线的节点。

#### Task `P4-T3`：Skill 风格库、特效库、提示词守卫与 5 步引导式工作台

- **范围**：`src/features/assets/SkillLibraryModal.tsx`、`src/features/wizard/WizardPage.tsx`、`src-tauri/resources/skills/`。
- **要求**：
  - 内置开箱即用的风格 Skill（日系赛璐璐、新海诚光影、国风水墨、暗黑赛博、3D 电影感等 ≥10 套）、20 套运镜/特效预设、10 条一致性提示词守卫、以及编剧/分镜导演 Agent Skill。
  - 支持导入/导出 `.zip` Skill 包（兼容 `manifest.json` + 参考图 + 规则 Markdown），Skill 可同时拖拽到画布作为 `StyleNode`，也可在导演 Agent 对话中 `@skill` 激活。
  - 实现 5 步引导式向导视图（`1. 剧本与世界观 → 2. 角色与风格 Skill → 3. 分镜与导演台 → 4. 画面/视频/配音生成 → 5. 剪辑成片`），底层与无限画布读写同一 `project` 状态，可随时无损互切。
- **验收标准 & 验证**：
  - 验证引导模式修改分镜/角色后切入无限画布实时同步；验证 ZIP Skill 包导入解析。

#### Task `P4-T4`：可选本地 MCP Server 桥接（与 `infinite-canvas` 生态互通）

- **范围**：`src-tauri/src/mcp/mod.rs`（默认关闭，需用户在设置中手动开启并仅监听 `127.0.0.1` + 一次性 Bearer Token）。
- **要求**：
  - 暴露核心 MCP Tools（`canvas_get_state`, `canvas_apply_ops`, `character_list`, `storyboard_get`, `job_queue`），允许用户通过本地 Codex / Claude Code 直接协同编辑 Frame Studio 画布。
- **验收标准 & 验证**：
  - 本地 JSON-RPC MCP 握手与 `tools/list`、`canvas_get_state` 集成测试。

---

### Phase 5：AI 剪辑工作台（FFmpeg 合片）与本地工具中心（预计 2 周）

**阶段目标**：完成从分镜素材到带配音、BGM、字幕的最终成片交付，补齐 `gonghaosnail.com/workflow` 的剪辑台与离线工具能力。

#### Task `P5-T1`：本地 FFmpeg 检测与媒体处理核心层（`src-tauri/src/media/`）

- **范围**：`src-tauri/src/media/{ffmpeg.rs, compose.rs, tools.rs}`。
- **要求**：
  - 自动探测系统 PATH 或用户配置的 `ffmpeg`/`ffprobe` 可执行文件（禁止任意 Shell 拼接，严格使用 `Command::new(path).args([...])` 参数数组防注入）。
  - 实现核心操作：多镜头拼接（支持硬切/淡入淡出转场）、多音轨混音（配音闪避 BGM Ducking）、SRT 字幕烧录、视频抽关键帧、视频裁切与压缩、音视频分离、静音检测智能切分、`.cube` LUT 调色滤镜。
- **验收标准 & 验证**：
  - 单元测试校验 FFmpeg 参数构造安全；在装有 FFmpeg 的环境用合成测试样本验证 MP4 输出与时长精度。

#### Task `P5-T2`：AI 剪辑工作台（多轨时间线 + 自然语言 AI 粗剪）

- **范围**：`src/features/timeline/{TimelinePage.tsx, TrackCanvas.tsx, PreviewPlayer.tsx, AiRoughCutBar.tsx}`。
- **要求**：
  - 支持一键从无限画布/分镜表导入全部已生成视频镜头、对白配音与字幕，自动按分镜顺序排列到 5 条轨道（视频轨、配音轨、音效轨、BGM 轨、字幕轨）。
  - 支持拖拽排序、左右裁切出入点、音量调节、实时合成预览与「导出成片 MP4 / 导出工程剪映草稿 JSON（可选）」。
  - 自然语言 AI 粗剪栏：输入如「把镜头 2 缩短到 3 秒，高潮部分加淡入淡出，BGM 压低 6dB」→ Agent 输出 Timeline Ops JSON 预览并应用。
- **验收标准 & 验证**：
  - Playwright E2E 验证导入分镜素材、裁剪 Clip、编辑字幕并触发导出命令。

#### Task `P5-T3`：本地离线工具中心（`features/tools/`）

- **范围**：`src/features/tools/ToolsHubPage.tsx`。
- **要求**：
  - 集成 8 个高频离线实用工具（处理结果一键存入项目资产库，可直接拖回无限画布）：
    1. 视频关键帧提取器
    2. 分镜宫格切分器（4/9/25 格）
    3. 视频裁剪与压缩
    4. 音视频分离 / MP4 转 MP3
    5. 音频裁剪与静音智能切分
    6. LUT 电影调色台（内置 12+ LUT + 自定义 `.cube`）
    7. 图片格式互转与无损缩放
    8. 人脸修复（直连 ComfyUI CodeFormer/GFPGAN 模板）
- **验收标准 & 验证**：
  - Playwright 验证工具中心页面导航、参数校验与结果入库流转。

---

### Phase 6：3D 导演台 V2、性能优化与发布验收（预计 2–3 周）

**阶段目标**：对标 ComfyReel 3D 导演台 V2 实现镜头调度预演，并完成大画布性能治理与安装包发布验收。

#### Task `P6-T1`：Three.js 3D 导演台核心视口与摆拍引擎

- **范围**：`src/features/director3d/{Director3DModal.tsx, SceneEngine.ts, MannequinRig.ts, CameraRig.ts}`。
- **要求**：
  - 双视角切换（导演自由视角 / 机位取景框视角 + 画幅遮罩）、9 套内置基础场景模板（双人对话、街道、室内等）、360° 全景天空盒导入（可接收画布生成的全景图）。
  - 可添加几何体/道具/灯光与**可摆姿人偶（Mannequin）**，支持 20 套姿势预设与基础骨骼关节旋转调节。
  - 可添加多机位，调节焦段（14–135mm / FOV）与目标跟随（Look-At）。
- **验收标准 & 验证**：
  - WebGL 上下文卸载无内存泄漏；支持保存 3D 场景状态 JSON 至 `Director3DNode`。

#### Task `P6-T2`：3D 动画时间轴与深度/线稿导出回 2D 画布

- **范围**：`src/features/director3d/{TimelineBar.tsx, ExportRenderer.ts}`。
- **要求**：
  - `0–10s` 关键帧时间轴（支持机位位置/焦距与角色位姿关键帧插值）。
  - 支持一键渲染导出**三类参考资产**回到 2D 画布：标准截图、深度图（Depth Pass）、线稿/轮廓图（Exact Lineart Pass），以及关键帧序列/WebM 运动参考视频，直接连入 `ImageGenNode` / `VideoGenNode` 的 `pose3d_in` 端口驱动 ControlNet 与视频运镜！
- **验收标准 & 验证**：
  - 验证导出深度图/线稿图成功存入本地 `assets` 并自动生成连线指向下游生图/生视频节点。

#### Task `P6-T3`：性能治理、端到端冒烟套件与 Windows 发布验收

- **范围**：全仓库性能审查、`tests/` 扩展、`scripts/desktop-smoke.mjs` 升级。
- **要求**：
  - 大画布（100+ 节点含图片/视频）低缩放比自动降级渲染（隐藏非聚焦节点详细控件、仅保留缩略图，暂停视口外 `<video>` 解码）。
  - 完整端到端验收场景：建角 → 生成三视图锚点 → Agent 编剧拆镜建图 → ComfyUI 生成首帧与视频（Mock/真机双套测试）→ VLM 一致性检查 → 时间线合片导出 MP4。
  - 跑通全量门禁：`npm run check && npm run build && npm test && npm run desktop:check && npm run desktop:lint && cargo test && npm run test:desktop`。

---

## 6. Agent 执行纪律、风险控制与待确认决策

### 6.1 给后续 Coding Agent 的强制执行铁律

1. **严格单任务增量推进**：每次只执行 1 张 Task Card，完成后必须运行：
   - 前端：`npm run check`（`tsc` + `eslint --max-warnings 0` + `prettier --check`）及 `npm test`
   - Rust：`cargo test`、`cargo clippy --all-targets -- -D warnings`、`cargo fmt -- --check`
2. **禁止巨石文件**：前端任意 `.tsx` / `.ts` 文件超过 450 行必须拆分；禁止把业务逻辑、IPC 调用与画布渲染混写在同一组件中。
3. **双侧 Schema 强一致**：凡改动持久化结构或 IPC 载荷，必须同步更新 `src/shared/schemas/`（Zod）与 `src-tauri/src/`（Serde），并附带边界单测。
4. **资产绝不进 JSON**：工作流与项目 JSON 中严禁存放 Base64 图片/视频/音频，只能存储 `assetId` 引用；所有媒体实体一律落盘本地 `assets/` 并通过 `media://` 访问。
5. **安全边界不可退让**：API Key 与远程 ComfyUI 鉴权 Token 仅存 OS Keyring / DPAPI；FFmpeg 与外部进程禁止通过 Shell 字符串拼接执行；浏览器预览模式永不伪造原生执行成功。

### 6.2 核心技术风险与缓解策略

| 风险项                                | 影响                                               | 缓解策略                                                                                                                       |
| ------------------------------------- | -------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------ |
| 本地显存不足导致视频/锁脸 OOM         | 用户本地 8GB/12GB 显卡无法运行 48GB 云端同款工作流 | 内置模板按 `8GB / 12GB / 24GB / 48GB` 分级（如 Wan 1.3B / GGUF 量化 + SDXL/Flux FP8）；同时支持显式配置云端/局域网 GPU ComfyUI |
| ComfyUI 自定义节点生态碎片化          | 导入他人工作流因缺插件报错                         | 引入 `/object_info` 预检器，运行前静态比对缺失节点类名与模型文件名，给出明确清单而非神秘 HTTP 400                              |
| 多镜头长视频角色仍出现微漂移          | 观感割裂                                           | 四重防跑偏（DNA 文本 + 锚点图 + LoRA + VLM 质检）叠加「首尾帧续拍」机制，允许单镜头独立重绘与局部重绘                          |
| 100+ 多媒体节点导致 WebView2 内存飙升 | 画布卡顿或白屏                                     | 缩略图强制 ≤512px、画布按缩放比虚拟化 LOD、视口外视频自动释放解码器                                                            |

### 6.3 动手编码前需你确认的 4 个决策点

1. **应用形态确认**：是否继续以当前的 **Tauri 2 桌面应用（`frame-studio`）** 作为主载体（最利于对接本地 ComfyUI、FFmpeg、本地大容量素材与安全密钥），仅保留 Web 预览模式？
2. **ComfyUI 部署范围**：除了本机 `127.0.0.1:8188`，是否需要像 ComfyReel 那样支持显式配置**局域网或云端 GPU（如仙宫云/AutoDL 等远程 ComfyUI 地址）**？（本计划默认在 Phase 1 通过安全开关同时支持本地 + 远程）。
3. **`Fengkejun/stable-diffusion` 处置方式**：鉴于该仓库实为 2022 年 CompVis SD v1 PyTorch 1.11 命令行源码，你是否认可**「以 ComfyUI 为唯一主力本地推理引擎，仅在后端抽象中保留可选 `sd-worker` FastAPI 适配接口」**，还是你手头已有基于该仓库修改的专属脚本/权重必须强绑定？
4. **首批优先落地范围**：建议先按 **Phase 0 → Phase 3**（多端口基建 + ComfyUI 深度引擎 + 无限画布 + 角色造型室与防跑偏）作为第一大里程碑跑通核心动漫生成闭环，再推进 **Phase 4–6**（导演 Agent / 剪辑台 / 3D 导演台）。你希望调整各阶段的优先顺序吗？
