# Frame Studio v2.0 总工作清单与剩余开发计划

> **最后更新**：2026-12-18  
> **当前版本基线**：`Phase 0` 已完成并通过全量前后端自动化验证（本机 `main` 分支）  
> **配合主控设计文档**：[refactoring-master-plan.md](./refactoring-master-plan.md)

---

## 1. 项目总进度总览

本项目目标是把 `frame-studio` 重构为**本地优先的 AI 动漫短视频导演 Agent + ComfyReel 级无限画布创作平台**，解决「角色造型生成与防跑偏」「AI 自动编剧拆镜建图」「本地 ComfyUI 生图/生视频/配音」「FFmpeg 剪辑成片」全链路闭环。

- **总工作量**：**7 个阶段（Phase 0 ~ Phase 6），共 25 张原子任务卡**
- **已完成工作**：**Phase 0（4 / 4 任务卡，16%）** — 底层数据库、资产库、多端口 DAG 与 Zustand 状态基建全部就绪
- **剩余待完成**：**Phase 1 ~ Phase 6（21 / 25 任务卡，84%）**
  - **第一里程碑剩余（P0 核心闭环，Phase 1 ~ Phase 4）**：15 张任务卡
  - **第二里程碑剩余（P1 后期成片与工具，Phase 5）**：3 张任务卡
  - **第三里程碑剩余（P2 3D 导演台与发布验收，Phase 6）**：3 张任务卡

```mermaid
flowchart LR
    P0["Phase 0 ✅ 已完成\n基建/SQLite v6/资产库/多端口DAG/Zustand"]
    P1["Phase 1 ⬜ 下一步\nComfyUI 深度引擎 & 模板槽位"]
    P2["Phase 2 ⬜ 待开发\nComfyReel 级无限画布 & 媒体节点"]
    P3["Phase 3 ⬜ 待开发\n角色造型室 & 四重防跑偏引擎"]
    P4["Phase 4 ⬜ 待开发\nAI 导演 Agent / Skill 库 / MCP"]
    P5["Phase 5 ⬜ 待开发\nAI 剪辑台 (FFmpeg) & 工具中心"]
    P6["Phase 6 ⬜ 待开发\n3D 导演台 V2 & 发布验收"]

    P0 --> P1 --> P2 --> P3 --> P4 --> P5 --> P6
```

---

## 2. 总工作全集状态表（全部 25 张任务卡）

| Task ID | 所属阶段 | 优先级 | 当前状态  | 任务名称                                           | 核心交付物                                                                       | 前置依赖         |
| ------- | -------- | ------ | --------- | -------------------------------------------------- | -------------------------------------------------------------------------------- | ---------------- |
| `P0-T1` | Phase 0  | P0     | ✅ 已完成 | SQLite v3→v6 迁移与模块化 DAO                      | `src-tauri/src/db/*`（项目/角色/资产/模板/任务/Skill/时间线）                    | 无               |
| `P0-T2` | Phase 0  | P0     | ✅ 已完成 | 本地内容寻址资产存储与 `media://` 协议             | `src-tauri/src/assets/mod.rs`、Range 分片、CSP 放行                              | `P0-T1`          |
| `P0-T3` | Phase 0  | P0     | ✅ 已完成 | 多输入具名端口 DAG 模型（Schema v2）               | Rust `types.rs` + TS `schemas/workflow.ts` 11 类节点与多端口校验                 | `P0-T1`          |
| `P0-T4` | Phase 0  | P0     | ✅ 已完成 | 前端 Zustand 分层 Store 重构                       | `src/stores/{useCanvas,useAsset,useJob,useProject}Store.ts`                      | `P0-T3`          |
| `P1-T1` | Phase 1  | P0     | ⬜ 待开发 | ComfyUI 模板槽位协议与内置动漫模板库               | `@prompt`/`{{slot}}` 解析器 + 6 套内置生图/锁脸/生视频/配音模板                  | `P0-T1`          |
| `P1-T2` | Phase 1  | P0     | ⬜ 待开发 | ComfyUI HTTP 全链路与双引擎抽象                    | `/object_info` 模型发现、`/upload/image`、`/view` 自动入库、`MediaBackend` Trait | `P0-T2`, `P1-T1` |
| `P1-T3` | Phase 1  | P0     | ⬜ 待开发 | ComfyUI WebSocket 实时进度与潜空间预览             | `/ws` 断线重连、`job:updated`/`job:preview` 事件推送、统一队列调度器             | `P1-T2`, `P0-T4` |
| `P1-T4` | Phase 1  | P0     | ⬜ 待开发 | 连接与 ComfyUI 模板管理中心 UI                     | 3 页签管理中心（LLM/VLM、ComfyUI 模板与模型发现、硬件与可选 SD Worker）          | `P1-T1`~`P1-T3`  |
| `P2-T1` | Phase 2  | P0     | ⬜ 待开发 | 无限画布视觉外壳、空态 5 卡片与悬浮栏              | 全屏画布、空态 5 卡片、左下悬浮 Dock、右下控制条、右键与双击建节点               | `P0-T4`          |
| `P2-T2` | Phase 2  | P0     | ⬜ 待开发 | 多模态节点卡片与 5 段式「影视指导」Composer        | 10+ 节点卡片内嵌预览与进度条、风格/配色/构图/相机/运镜节奏悬浮栏                 | `P1-T3`, `P2-T1` |
| `P2-T3` | Phase 2  | P0     | ⬜ 待开发 | 节点上下文工具栏与图片编辑套件                     | 宫格切分(4/9/25)、Mask 涂抹重绘弹窗、放大、VLM 反推提示词、首尾帧续拍            | `P2-T2`, `P1-T2` |
| `P2-T4` | Phase 2  | P0     | ⬜ 待开发 | `Ctrl+G` 编组、工具箱宏与资产管理抽屉              | `GroupNode` 保存复用宏、资产抽屉（双 Tab/搜索/星标/分类拖拽入画布）              | `P2-T1`, `P0-T2` |
| `P3-T1` | Phase 3  | P0     | ⬜ 待开发 | 角色库与 5 页签「角色造型室」UI                    | 3 种建角路径、多属性筛选、多状态变体、5 页签造型与音色绑定                       | `P0-T1`, `P0-T2` |
| `P3-T2` | Phase 3  | P0     | ⬜ 待开发 | 一键角色锚点资产包（三视图+表情九宫格）            | 自动化三视图/表情九宫格/纯净人脸锚点生成与版本回写                               | `P3-T1`, `P1-T3` |
| `P3-T3` | Phase 3  | P0     | ⬜ 待开发 | 四重防跑偏编译管道（Anti-Drift Compiler）          | 剧本/分镜强制角色约束 + 提示词 DNA + 锚点图 + LoRA 栈 + 多人防混淆               | `P3-T2`, `P2-T2` |
| `P3-T4` | Phase 3  | P0     | ⬜ 待开发 | VLM 角色一致性质检门禁（可选自动审核）             | 对比锚点图与生成帧、0–100 评分、偏差说明与一键修正词重绘                         | `P3-T3`          |
| `P4-T1` | Phase 4  | P0     | ⬜ 待开发 | 原子 Canvas Ops 事务引擎（对标 `infinite-canvas`） | Zod `CanvasOp[]` dry-run 校验、原子回滚、单次整批撤销                            | `P2-T1`, `P0-T4` |
| `P4-T2` | Phase 4  | P0     | ⬜ 待开发 | 内置 AI 动漫导演 Agent（Tool Calling + 审批）      | 对话面板、11 个导演工具、一键编排整片画布流、导演台格式化、渲染审批卡            | `P4-T1`, `P3-T3` |
| `P4-T3` | Phase 4  | P1     | ⬜ 待开发 | Skill 风格库/特效库与 5 步引导式制片向导           | ≥10 套风格 Skill、20 运镜特效、10 防跑偏守卫、ZIP 导入、引导↔画布无损互通        | `P4-T2`, `P2-T4` |
| `P4-T4` | Phase 4  | P1     | ⬜ 待开发 | 可选本地 MCP Server 桥接                           | `127.0.0.1` + Bearer Token，对外暴露 Canvas Ops 给 Codex/Claude Code             | `P4-T1`          |
| `P5-T1` | Phase 5  | P1     | ⬜ 待开发 | 本地 FFmpeg 检测与媒体处理核心层                   | 镜头拼接转场、配音/BGM 混音闪避、SRT 字幕、抽帧、静音切分、LUT 调色              | `P0-T2`          |
| `P5-T2` | Phase 5  | P1     | ⬜ 待开发 | AI 剪辑工作台（多轨时间线 + AI 粗剪）              | 5 轨时间线、一键导入分镜素材、自然语言 AI 粗剪指令、MP4 导出                     | `P5-T1`, `P4-T2` |
| `P5-T3` | Phase 5  | P1     | ⬜ 待开发 | 本地离线工具中心（8 项高频工具）                   | 关键帧提取、宫格切分、裁剪压缩、MP4 转 MP3、音频切分、LUT、格式转换、人脸修复    | `P5-T1`          |
| `P6-T1` | Phase 6  | P2     | ⬜ 待开发 | Three.js 3D 导演台视口与摆拍引擎                   | 双视角、9 场景模板、360° 全景天空盒、20 姿势可摆人偶、多机位 FOV                 | `P2-T2`          |
| `P6-T2` | Phase 6  | P2     | ⬜ 待开发 | 3D 动画时间轴与深度/线稿导出回 2D 画布             | 0–10s 关键帧插值、渲染截图/深度图/线稿图/参考视频回流画布驱动生图生视频          | `P6-T1`, `P0-T2` |
| `P6-T3` | Phase 6  | P1     | ⬜ 待开发 | 大画布性能治理、端到端验收与安装包发布             | 100+ 节点低缩放 LOD 虚拟化、全链路 E2E 冒烟测试、Windows 发布包构建              | `P5-T2`, `P6-T2` |

---

## 3. 已完成工作归档（Phase 0 代码基线）

后续 Agent 可直接基于以下已完成设施开展 Phase 1 开发，**无需重复建设**：

1. **数据库与迁移（`user_version = 6`）**：`src-tauri/src/db/` 已建齐 `projects`、`characters`、`character_states`、`assets`、`comfy_templates`、`jobs`、`skills`、`toolbox_macros`、`agent_sessions`、`timelines` 表与 CRUD DAO，支持 v3 老库无损迁移与任务崩溃恢复。
2. **本地资产库与 `media://` 协议**：`src-tauri/src/assets/mod.rs` 已实现 SHA-256 去重落盘、防路径穿越、引用计数安全删除与 HTTP Range 分片读取；前端通过 `src/shared/lib/mediaUrl.ts` 生成安全 URL。
3. **多端口 DAG 模型（Schema v2）**：`src-tauri/src/workflow/types.rs` 与 `src/shared/schemas/workflow.ts` 已双向对齐 11 类节点和具名多输入端口校验（支持单值端口上限 1、多角色/参考图端口上限 8、环路检测及 v1 旧图兼容）。
4. **Zustand 分层状态与依赖**：已安装 `zustand` 与 `lucide-react`，完成 `useCanvasStore`、`useAssetStore`、`useJobStore`、`useProjectStore` 拆分。
5. **当前绿色基线**：`npm run check`、`npm run build`、Playwright 5/5、`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check`、`cargo test --lib` 17/17 全部通过。

---

## 4. 剩余工作详细开发计划（Phase 1 ~ Phase 6）

### 里程碑 A（P0 核心必做闭环）：Phase 1 → Phase 4

#### Phase 1：ComfyUI 深度引擎、动态模板槽位与统一任务调度（4 张卡）

- **新增 Cargo 依赖**：`reqwest` 开启 `multipart` + `stream`、`tokio-tungstenite`、`futures-util`（联网环境安装后提交 `Cargo.lock`）。
- **`P1-T1` 模板槽位协议与内置模板库**
  - 文件：`src-tauri/src/comfyui/template.rs`、`src-tauri/resources/templates/comfyui/*.json`、`src-tauri/src/commands/templates.rs`。
  - 要求：同时识别 `_meta.title` 的 `@tag`（如 `@prompt`、`@char_face_1`、`@start_frame`、`@lora_1`）和字段值的 `{{slot}}` 语法；内置 6 套按 `8GB/12GB/24GB` 标注显存的模板骨架（文生图、角色三视图、角色锁脸首帧、遮罩重绘、Wan 图生视频、本地 TTS 配音）；提供模板 CRUD 与槽位解析 Command。
  - 验收：单测验证数字/字符串/图像槽位类型安全替换与缺失必填槽位报错。
- **`P1-T2` ComfyUI HTTP 全链路 & `MediaBackend` 抽象**
  - 文件：`src-tauri/src/comfyui/client.rs`、`src-tauri/src/engines/mod.rs`。
  - 要求：实现 `/object_info`（发现 Checkpoint/UNET/LoRA/自定义节点类名）、`/upload/image`（上传本地资产）、`/prompt`、`/interrupt`、`/history/{id}`、`/view`（下载产物并写入本地 `assets` 表）；增加设置项 `comfyui.allow_remote`（默认仅回环，显式开启后支持局域网/云端 GPU + Keyring/DPAPI 鉴权 Token）；抽象 `MediaBackend` Trait 预留可选 `sd-worker`（承接 `Fengkejun/stable-diffusion` 遗留权重/脚本）。
  - 验收：Mock HTTP Server 集成测试跑通「上传参考图 → 编译提交 → 拉取历史 → 产物自动入库」。
- **`P1-T3` WebSocket 实时进度/潜空间预览 & 统一任务调度器**
  - 文件：`src-tauri/src/comfyui/ws.rs`、`src-tauri/src/workflow/scheduler.rs`。
  - 要求：建立 `/ws?clientId=...` 长连接与指数退避重连；解析 `progress`/`executing`/`executed` 与二进制预览帧（限频 ≤3fps），通过 Tauri Event `job:updated` / `job:preview` 实时更新前端 `useJobStore`；提供 `queue_node_job`、`cancel_job`、`list_project_jobs`、`retry_job`。
  - 验收：模拟 WS 帧流单元测试与取消中断测试。
- **`P1-T4` 连接与 ComfyUI 模板管理中心 UI**
  - 文件：重构 `src/features/connections/`（拆分 `LlmConnectionsTab.tsx`、`ComfyTemplatesTab.tsx`、`HardwareAndEnginesTab.tsx`）。
  - 要求：展示已发现的本机模型/LoRA 清单、模板缺失节点预检诊断、拖拽导入 ComfyUI API JSON 并可视化高亮识别出的槽位。
  - 验收：`npm run check && npm test` 全通过。

#### Phase 2：ComfyReel 级无限画布重构与多模态节点（4 张卡）

- **新增前端依赖**：`@radix-ui/react-dialog`、`@radix-ui/react-tabs`、`@radix-ui/react-popover`、`@radix-ui/react-dropdown-menu`、`@radix-ui/react-slider`；Rust 新增 `image` crate（缩略图与服务端宫格切分）。
- **硬性约束**：严格禁止重蹈 `infinite-canvas` 195KB 单文件巨石，单组件文件上限 **≤450 行**。
- **`P2-T1` 无限画布视觉外壳、空态 5 卡片与悬浮工具栏**
  - 文件：`src/features/canvas/{CanvasPage.tsx, EmptyStarterGrid.tsx, FloatingDock.tsx, CanvasControls.tsx, ContextMenu.tsx}`。
  - 要求：全屏画布、空画布 5 卡片启动器、左下悬浮 Dock（`+节点`/`资产管理`/`素材库`/`角色造型室`/`生成历史`/`引擎状态灯`）、右下快捷键/排版/小地图/缩放菜单、双击画布搜索建节点与拖线松手推荐下游节点。
- **`P2-T2` 多模态节点卡片 & 5 段式「影视指导」悬浮 Composer**
  - 文件：`src/features/canvas/nodes/*`、`src/features/canvas/composer/*`。
  - 要求：为全部 10+ 节点实现专用卡片（图像/视频/音频节点直接展示 `media://` 预览、去噪进度条与实时潜空间预览）；选中生图/生视频节点在下方展开悬浮 Composer，集成模板选择、多 LoRA 权重栈、**5 段式影视指导**（风格 / 16 电影配色 / 13 构图规则 / 机身镜头焦段光圈相机轮 / 20 运镜与 9 节奏 + 多镜头分时段输入）与规格胶囊。
- **`P2-T3` 节点顶部上下文工具栏与图片编辑套件**
  - 文件：`src/features/canvas/toolbar/*`、`src/features/canvas/editors/{GridSplitModal.tsx, MaskInpaintModal.tsx, CropModal.tsx}`、Rust `assets/image_ops.rs`。
  - 要求：图像工具（4/9/25 宫格切分自动展开子图节点、Mask 画笔涂抹局部重绘、高清放大、VLM 反推提示词、裁剪旋转、设为角色锚点、全屏对比）；视频工具（尾帧一键续拍、抽帧为图节点、发送到剪辑台）；音频工具（裁切、存为音色）。
- **`P2-T4` `Ctrl+G` 编组、工具箱宏与资产管理抽屉**
  - 文件：`src/features/assets/{AssetDrawer.tsx, HistoryDrawer.tsx, ToolboxModal.tsx}`。
  - 要求：多选 `Ctrl+G` 成组并可保存为 `toolbox_macros` 一键拖出复用；左抽屉支持「画布/资产」双 Tab、搜索、星标、1–5 星评分、分类标签及拖拽资产直入画布。

#### Phase 3：角色造型室与「四重防跑偏」一致性引擎（4 张卡）

- **`P3-T1` 角色库与 5 页签「角色造型室」UI**
  - 文件：`src/features/characters/{CharacterLibraryModal.tsx, CharacterStudioModal.tsx, CharacterCreateWizard.tsx}`、`src/stores/useCharacterStore.ts`、Rust `commands/characters.rs`。
  - 要求：多属性筛选（性别/年龄/时代/体型/发色）、全局/项目角色库切换；支持 3 种建角方式（文生角色 / 参考图反推 / 克隆衍生）；5 页签编辑（脸部精修、脸部与身体特征、身材塑形、服装造型、音色音调）及多状态管理（默认/战损/换装/不同年龄）。
- **`P3-T2` 一键角色锚点资产包**
  - 文件：`src/features/characters/anchorPipeline.ts`。
  - 要求：一键触发三视图模板 + 表情九宫格模板生成，并自动切分/绑定 `primary_asset_id`、`turnaround_asset_id`、`expression_grid_asset_id`、`face_anchor_asset_id`。
- **`P3-T3` 四重防跑偏编译管道（Anti-Drift Compiler）**
  - 文件：`src-tauri/src/agent/compiler.rs`（纯函数核心，要求 ≥15 个边界单测）。
  - 要求：
    1. 编剧/分镜层：自动注入相连角色的完整圣经与禁改项，强制 `shot.characterRefs` 绑定真实角色 ID 与状态；
    2. 文本层：按确定性模板拼接 `[Visual DNA] + [状态服装] + [镜头/影视指导] + [风格] + [一致性守卫词]`；
    3. 锚点与权重层：自动映射 `@char_face_1..2`、`@char_sheet_1..2`、`@lora_1..3`；
    4. 多人同框（≥2 人）：自动注入空间位置约束与 `两人不混淆` 守卫。
- **`P3-T4` VLM 角色一致性质检门禁**
  - 文件：`src-tauri/src/llm/vision.rs`、`src/features/agent/ConsistencyBadge.tsx`。
  - 要求：支持视觉模型对比角色锚点图与生成分镜图，返回 `{score, faceMatch, outfitMatch, hairMatch, issues[], suggestedPromptFix}`；低于阈值时画布节点标黄并提供「一键应用修复词重绘」。

#### Phase 4：AI 动漫导演 Agent、Skill 风格库与 MCP 桥接（4 张卡）

- **`P4-T1` 原子 Canvas Ops 事务引擎**
  - 文件：`src/features/canvas/ops/{schema.ts, executor.ts}`。
  - 要求：参考 `Fengkejun/infinite-canvas/canvas-agent`，实现 `addNode` / `updateNodeConfig` / `removeNode` / `connect` / `disconnect` / `createGroup` / `autoLayout` / `focusNode` 批量事务执行、dry-run 校验失败整批回滚、单条 Undo 快照一键回滚。
- **`P4-T2` 内置 AI 动漫导演 Agent**
  - 文件：`src-tauri/src/agent/{runtime.rs, tools.rs}`、`src/features/agent/DirectorPanel.tsx`、`src/stores/useAgentStore.ts`。
  - 要求：支持 OpenAI Tool Calling（及本地 Ollama JSON-ReAct 降级）；实现 11 个核心导演工具，重点提供 `pipeline_build_anime_flow`（根据分镜一键编排「角色锚点列 → 风格节点 → 逐镜头首帧生图 → 逐镜头视频 → 配音」完整带连线子图）与「整理成导演台格式」；批量提交渲染前弹出审批卡片。
- **`P4-T3` Skill 风格库、特效库与 5 步引导式制片向导**
  - 文件：`src/features/assets/SkillLibraryModal.tsx`、`src/features/wizard/WizardPage.tsx`、`src-tauri/resources/skills/`、`src-tauri/src/commands/skills.rs`（Rust 新增 `zip` crate）。
  - 要求：内置 ≥10 套动漫风格 Skill、20 套运镜/特效预设、10 条防跑偏守卫；支持 `.zip` Skill 包导入导出；实现 5 步引导向导并与无限画布无损双向同步同一 `project`。
- **`P4-T4` 可选本地 MCP Server 桥接**
  - 文件：`src-tauri/src/mcp/mod.rs`。
  - 要求：默认关闭，用户显式开启后仅监听 `127.0.0.1` + 一次性 Bearer Token，暴露核心 Canvas Ops / Character / Storyboard / Job MCP 工具给外部 Codex/Claude Code。

---

### 里程碑 B（P1 后期成片与本地工具）：Phase 5（3 张卡）

- **`P5-T1` 本地 FFmpeg 检测与媒体处理核心层**
  - 文件：`src-tauri/src/media/{ffmpeg.rs, compose.rs, tools.rs}`。
  - 要求：探测本机 `ffmpeg`/`ffprobe`，严格通过 `Command::args` 数组调用（禁止 Shell 拼接）；实现多镜头拼接转场、配音闪避 BGM 混音、SRT 字幕烧录、抽帧、裁剪压缩、音视频分离、静音切分与 `.cube` LUT 调色。
- **`P5-T2` AI 剪辑工作台（多轨时间线 + AI 粗剪）**
  - 文件：`src/features/timeline/{TimelinePage.tsx, TrackCanvas.tsx, PreviewPlayer.tsx, AiRoughCutBar.tsx}`、`src/stores/useTimelineStore.ts`。
  - 要求：一键导入全部分镜视频/配音/字幕至 5 轨时间线；支持拖拽排序、裁切、音量调节、实时预览、自然语言 AI 粗剪指令与导出成片 MP4。
- **`P5-T3` 本地离线工具中心**
  - 文件：`src/features/tools/ToolsHubPage.tsx`。
  - 要求：集中提供 8 项本地工具（关键帧提取、宫格切分、视频裁剪压缩、MP4 转 MP3、音频静音切分、LUT 调色台、图片格式转换、ComfyUI 人脸修复），结果一键存入本地资产库。

---

### 里程碑 C（P2 3D 导演台与发布验收）：Phase 6（3 张卡）

- **新增前端依赖**：`three`、`@types/three`。
- **`P6-T1` Three.js 3D 导演台核心视口与摆拍引擎**
  - 文件：`src/features/director3d/{Director3DModal.tsx, SceneEngine.ts, MannequinRig.ts, CameraRig.ts}`。
  - 要求：导演视角/机位视角切换、9 套场景模板、360° 全景天空盒导入、20 套姿势可摆人偶与骨骼控制、多机位焦段（14–135mm）与目标跟随。
- **`P6-T2` 3D 动画时间轴与深度/线稿导出回 2D 画布**
  - 文件：`src/features/director3d/{TimelineBar.tsx, ExportRenderer.ts}`。
  - 要求：0–10s 关键帧动画插值；一键渲染导出标准截图、深度图（Depth Pass）、精确线稿图（Lineart Pass）及运动参考视频回到 2D 画布，直连 `pose3d_in` 驱动 ControlNet 与视频运镜。
- **`P6-T3` 性能治理、端到端验收与 Windows 发布包构建**
  - 要求：100+ 多媒体节点低缩放比自动 LOD 降级与视口外视频解码释放；补齐端到端冒烟测试并跑通 `npm run check && npm run build && npm test && npm run desktop:check && npm run desktop:lint && cargo test --lib && npm run test:desktop` 与 `npm run desktop:build`。

---

## 5. 后续 Coding Agent 接手执行规范

1. **接手顺序**：严格按 `P1-T1` → `P1-T2` → `P1-T3` → `P1-T4` → Phase 2 → Phase 3 → Phase 4 → Phase 5 → Phase 6 顺序领取；每次只做 **1 张任务卡** 并单独提交。
2. **新增 Tauri Command 三处同步**：任何新 Command 必须同步注册到 `src-tauri/src/lib.rs`、`src-tauri/build.rs` 和 `src-tauri/capabilities/main.json`。
3. **每次提交必跑门禁**：
   ```powershell
   npm run format:check
   npm run check
   npm run build
   npm test
   cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
   cargo clippy --manifest-path src-tauri/Cargo.toml --locked --all-targets -- -D warnings
   cargo test --lib --manifest-path src-tauri/Cargo.toml --locked
   ```
   （如修改了 `Cargo.toml` 依赖，先更新 `Cargo.lock` 后再带 `--locked` 验证。）
4. **安全与架构红线**：媒体文件严禁 Base64 写入工作流 JSON；密钥与远程 ComfyUI Token 严禁明文落盘；单前端文件严禁超过 450 行；浏览器预览模式永不伪造原生执行成功。
