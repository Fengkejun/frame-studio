# `Fengkejun/stable-diffusion` 源码审读

审读版本：[21f890f9da3cfbeaba8e2ac3c425ee9e998d5229](https://github.com/Fengkejun/stable-diffusion/tree/21f890f9da3cfbeaba8e2ac3c425ee9e998d5229)。来源确认使用 `git ls-remote` 所见 HEAD；GitHub 公开 README、指定版本的文件页面及运行说明用于审读。当前机器未建立仓库克隆副本，未运行 Python、安装依赖、下载权重或执行推理；以下不是运行验收。

用途：确定该仓库与 Frame Studio 之间合理的功能边界和融合方式，详见[本地与云端制作计划](../spec/local-cloud-production.md)。

## 仓库是什么

README 标题为 Stable Diffusion 的潜空间文本到图像模型。其描述的 v1 架构使用冻结 CLIP ViT-L/14 文本编码器、860M UNet 与缩放因子为 8 的自编码器，面向 512×512 文生图；README 给出至少 10 GB 显存的参考门槛，并提供 PyTorch/CUDA 安装路线和 `scripts/txt2img.py`、`scripts/img2img.py` 采样入口。

可借鉴的功能范围：

- 文生图提示词、负面提示词、宽高、采样步数/方式、引导强度、随机种子、批量生成。
- 图生图以初始图及重绘强度控制构图和变化幅度。
- 本地 checkpoint、推理运行时和文件输出的分离。

它不提供视频生成、配音、字幕、人物库、时间线、Agent 多段恢复或统一 API Key 接入；不是用户前面提到的无限画布项目，也不因为其名含 Stable Diffusion 就等同于远程 SD 视频模型。

## 许可证与模型资产

README 声明根许可证为 CreativeML OpenRAIL-M，并说明权重是研究产物，使用限制及偏差请参照模型卡。代码许可不等于每个下载权重、第三方依赖、LoRA、ControlNet、预设和用户产物都共享同一条款。

计划采取：

1. 指定仓库作为功能/接口参考，不将完整 Python 环境、权重或外部脚本默认打进 Tauri 安装包。
2. 复用项目已存在的本机 ComfyUI 图片适配；用户安装并启动运行时，项目展示连接、checkpoint 选择、任务、候选、恢复和存储。
3. 若后续迁入任何上游代码，固定来源 commit、检查文件内许可证/第三方版权及实际改动，并保留声明；权重必须按具体 model card 和 revision 单独核对。
4. 下载模型前展示文件、来源、哈希、许可、硬件/依赖说明和所需空间；要求用户接受条款时不可跳过。镜像/量化权重必须单独登记其来源及内容哈希。
5. “开源”不视为不限用途授权；生成服务也须加入适用的安全措施，质量和偏差提示不可省略。

## 与当前项目的关系

当前 Frame Studio 有独立的本机 ComfyUI 接口：标准图片图、ComfyUI API 工作流导入、图片任务状态/原任务恢复、素材版本和用户选择；模型管理器能下载固定登记的 FLUX 文件。Ollama 也有模型目录和 pull 下载。两者不是通用模型中心：ComfyUI checkpoint 文件需由用户放入运行时约定目录，当前下载器只登记有限文件；ComfyUI 当前媒体输出路径主要按图片处理。

指定仓库与 Frame Studio 的合理连接是对本机 ComfyUI 图像能力补齐/验证，而不是合并两套框架：

```text
用户输入/人物档案
  → 本机 SD 文生图或参考图重绘（ComfyUI）
  → 候选图片版本与人物/镜头绑定
  → 本机/云端视频适配器（单独模型及协议）
  → 配音/字幕/时间线/FFmpeg 合成
  → 完整、可审看的 MP4 草稿
```

## 实施建议

- 首先为现有标准 ComfyUI SD 流程补齐图生图：加载参考图、VAE 编码、重绘强度和 seed/尺寸参数，先确认实际未提交代码状态，再以失败测试实施；不把 `denoise` 字段改动算作已验收。
- 解耦生图任务的来源上下文，让人物库和自由图片生成可在没有镜头 ID 时工作；生成结果继续成为项目素材的不可变版本。
- 模型中心登记完整工作流而非裸 checkpoint：至少包括 checkpoint、ComfyUI 版本、必要节点、参数边界、输出类型、尺寸和实测设备证据。
- 将 v1/SD 1.5 checkpoint 作为待评估本地图片候选，先验证来源、实际文件、兼容格式和许可；仓库 README 的 10 GB 显存仅为参考，不能据此对所有 RTX/Mac 宣称可跑。
- SDXL、ControlNet、LoRA 是单独扩展候选，需要节点、依赖、权重许可、资源和真实任务验证；不得误写成 v1 仓库自带能力。
- 人物“生成”与“保持一致”分开验收；一次出图成功不代表跨表情、服装、镜头或视频保持身份稳定。
- 视频生成需要实际视频模型/工作流，并独立验证图像条件、时长/帧数、音频、显存及任务恢复。把 SD 图片接 FFmpeg 做平移缩放可产生图像叙事视频，但不能描述为视频模型本地推理。

## 主要公开证据位置

由于本次没有克隆到本地，行号以指定版本的 GitHub 仓库相对路径/章节为定位，不表示当前工作区文件行号：

| 来源                                | 定位                                                                    | 可证事实                                                                                         |
| ----------------------------------- | ----------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------ |
| `README.md`                         | 开头说明、Requirements、Stable Diffusion v1、Weights                    | 潜空间文生图，v1 结构/512 分辨率和 10 GB 显存参考，Conda/PyTorch 安装，checkpoint 说明及用途限制 |
| `README.md`                         | “Reference Sampling Script” 和 `scripts/txt2img.py` 使用示例            | 采样脚本、提示词、默认 512、50 步、引导强度和 seed 参数                                          |
| `README.md`                         | “Image Modification with Stable Diffusion” 与 `scripts/img2img.py` 示例 | 输入图和 strength 的图生图入口                                                                   |
| `LICENSE`                           | CreativeML OpenRAIL-M 全文                                              | 仓库代码许可文本与限制条款                                                                       |
| `Stable_Diffusion_v1_Model_Card.md` | Intended use、Misuse、Limitations                                       | 许可和安全/偏差、能力限制背景                                                                    |
| `environment.yaml`                  | Conda 依赖                                                              | 旧 Python 环境定义；不等同于 Frame Studio 可直接捆绑的桌面运行时                                 |

## 本次审读范围限制

GitHub 页面可访问，参考 commit 已固定；由于当前环境未克隆上游仓库，未校验每个源文件的本地逐行内容、许可证依赖清单或权重文件哈希。网页提供的仓库/README 事实支持产品范围判断，不是上游执行或硬件性能验收。后续若直接迁入源码、下载权重或发行模型，需克隆所固定的 commit，逐项核对完整 LICENSE、requirements、具体脚本、第三方声明、模型卡和权重 revision。
