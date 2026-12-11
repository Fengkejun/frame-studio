# Stable Diffusion 集成说明

## 先说结论

当前项目可以同时使用两类能力，但它们不是同一个项目，也不是同一个运行时：

1. **本机 Stable Diffusion 图片生成**：通过本机 ComfyUI 执行。ComfyUI 加载放在 `models/checkpoints` 中的 Stable Diffusion checkpoint，项目负责提交任务、轮询、恢复、保存候选图，并把确认后的版本绑定到分镜首帧。
2. **SD 系列视频生成**：通过视频中转站的远程 `/v1/videos` 协议执行。项目只提交模型 ID、提示词、时长、尺寸、比例和可选首帧，视频由服务商远程生成后下载到本机。

因此，当前项目已经完成了“本机 SD 图片 + 远程 SD 视频”的融合。不会把远程视频模型误当成本机 Stable Diffusion 图片模型，也不会把目标仓库的 Python 环境和大模型权重直接打进桌面安装包。

## 三个名称的区别

### 1. 目标 GitHub 仓库

`Fengkejun/stable-diffusion` 是 Stable Diffusion v1 的研究和参考实现，主要提供：

- 文生图；
- 图生图和基于扩散去噪的图像修改；
- 采样步数、尺寸、种子、引导强度和批量生成等参数；
- 基于 PyTorch、Python 和 checkpoint 权重的本地推理示例。

README 中的参考命令是 `scripts/txt2img.py` 和 `scripts/img2img.py`。该仓库本身不是视频生成仓库，也没有提供当前项目所使用的远程 SD 视频接口。

### 2. 本机图片入口

当前项目的「首帧与素材 → 本机 ComfyUI → Stable Diffusion（本机 ComfyUI）」使用标准 ComfyUI 图：

`CheckpointLoaderSimple → CLIPTextEncode → EmptyLatentImage → KSampler → VAEDecode → SaveImage`

它可以加载兼容的 SD v1.x、SD 1.5、SDXL 等 checkpoint。目标 GitHub 仓库的原始 checkpoint 或转换后、且与 ComfyUI 兼容的模型，可以通过这个入口使用；具体是否兼容要以 ComfyUI 的模型加载和实际出图为准。

标准文生图使用上面的空 latent；选择参考图后，内置标准 SD 图生图会改用：

`LoadImage → ImageScale → VAEEncode → RepeatLatentBatch → KSampler → VAEDecode → SaveImage`

参考图可以是角色绑定的固定版本，也可以是导入或生成的本地素材版本，不必先绑定角色。重绘幅度 `denoise` 为 0.05–1.0；数值越低越保留参考结构，越高越偏向提示词重绘。参考图会按指定宽高缩放，比例不同时会拉伸。它是普通图生图，不等于人物身份保持。

ControlNet、LoRA、Depth 和其他复杂节点组合继续使用 ComfyUI 导出的 API 工作流接入；可用 `{{reference_image}}` 和数值占位符 `{{denoise}}`。内置 FLUX FP8 预设仍只支持文生图。项目不重复实现 Python 推理器。

### 3. SD 系列视频入口

当前视频模型表中的 `sd2.0`、`sd2.0-fast`、`sd2.0-mini` 和 `sd2.5` 属于视频中转站协议 `relay-sd-videos-v1`。它们通过远程服务的 `/v1/videos` 创建和查询任务，和目标 GitHub 仓库没有代码或模型权重关系。

当前已实现文生视频和单首帧图生视频；任务 ID、原任务恢复、视频下载、素材入库和视频版本选择沿用项目已有的视频任务机制。真实验证曾覆盖 `sd2.0-mini` 的 4 秒、480P 文生视频和单首帧图生视频；其他型号、尺寸和更复杂参考输入仍应以服务商实际权限和接口为准。

## 已完成的项目融合

- 首帧工作台提供本机 ComfyUI 的 Stable Diffusion 标准流程；
- 支持正面提示词、负面提示词、尺寸、步数、种子和候选数量；
- 内置标准 SD 图生图支持本地参考版本、重绘幅度、单次/批量候选及参数历史；重新打开表单保留幅度，但需重新明确选择参考图；
- 参考图上传失败或在上传期间停止时不发送生成请求；有任务号时恢复只查询/下载，不重复上传或生成；未知提交保持待核实；
- 支持导入 ComfyUI API 工作流，用于 LoRA、ControlNet 和其他节点组合，并支持 `{{denoise}}` 数值替换；
- 生成结果保存为不可变本地素材版本，用户明确选择后才成为镜头首帧；
- 视频工作台提供独立的 SD 视频中转站模型选项；
- SD 视频支持文生视频和首帧图生视频，远程任务可恢复查询，不会在结果不确定时自动重复提交；
- 图片节点和视频节点分别汇集已确认的版本，再交给后续时间线和成片节点。

## 本机准备方式

### Windows + NVIDIA

1. 安装并启动 ComfyUI；
2. 将与 ComfyUI 兼容的 Stable Diffusion checkpoint 放入 `ComfyUI\models\checkpoints`；
3. 重启 ComfyUI，使 `/object_info/CheckpointLoaderSimple` 能列出模型；
4. 在项目中检测 ComfyUI，选择模型并提交首帧任务；
5. 需要重绘时先导入或生成参考图，在「本机图生图参考图」选择固定版本并调整重绘幅度，再生成候选；确认前不会覆盖旧首帧。

项目不自动下载目标仓库的 v1 权重，因为权重体积、许可、下载来源和模型格式需要用户单独确认。应用内已有的模型下载器只管理明确登记的 FLUX 文件，不代表已登记 Stable Diffusion v1 权重。

### Apple Silicon

ComfyUI 可以在 Apple Silicon 上尝试运行，通常使用 PyTorch 的 MPS 后端或其他兼容配置。当前项目只要求 ComfyUI 提供本机 API，不依赖 NVIDIA CUDA；但具体速度、内存占用、节点兼容性和模型格式仍需要在对应 Mac 上实测。

## 硬件预估

以下是部署建议，不是成功保证：

- **用户提供的 RTX 4060 Laptop GPU 8 GB、32 GB 内存**：SD 1.5 / SD v1.x 在 512 或接近 512 的单张生成场景通常是可尝试的，但应从单张、较低批量和适中步数开始。目标仓库 README 以约 10 GB 显存作为参考，因此原始参考实现的默认配置可能需要降低尺寸、启用低显存/半精度选项或改用 ComfyUI 优化流程。SDXL、较大尺寸、批量生成、ControlNet 和多 LoRA 会明显增加显存压力。
- **同一台 Windows 机器运行本项目**：远程 SD 视频不占用本机 GPU 显存；本机 ComfyUI 图片生成才会占用 8 GB 显存。视频中转站的网络、账户权限和服务商额度是独立条件。
- **MacBook M1**：SD 1.5 / SD v1.x 可以尝试本机运行，但速度和可用内存取决于统一内存容量、ComfyUI 配置和节点。M1 不具备 NVIDIA CUDA；不能按 RTX 4060 的显存数据推断 Mac 的表现。远程 SD 视频仍可使用，只要网络和服务密钥可用。
- **FLUX.1-dev FP8**：当前项目另有 FLUX 预设，但它不是目标仓库中的 Stable Diffusion v1。该模型文件约 17 GB，通常不应把它作为 8 GB RTX 4060 或基础 M1 设备的首个本地验证目标。

## 边界与后续验证

本次融合完成的是统一工作流和适配入口，不宣称每个 checkpoint、ComfyUI 节点、GPU、Mac 配置或视频型号都已经真实生成验收。实际使用时仍需分别检查：

- checkpoint 格式、模型许可和模型卡限制；
- ComfyUI 版本、节点依赖和显存/统一内存余量；
- 目标分辨率、批量数量和采样步数；
- 远程视频服务的模型权限、额度、实际计费和返回视频质量。
