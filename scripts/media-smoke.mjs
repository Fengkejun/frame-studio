import { reloadFixtureProject } from './native-fixture-project.mjs'
import http from 'node:http'
import { readFile } from 'node:fs/promises'
import path from 'node:path'
import { expect } from '@playwright/test'

// A protocol fixture, not a model. Tests real desktop IPC, HTTP, files and SQLite.
export async function testMedia(page, root) {
  const png = await readFile(path.join(root, 'src-tauri/icons/128x128.png'))
  const submissions = []
  const uploads = []
  let hold = false
  let fail = false
  let reject = false
  let downloadFails = false
  let loseResponse = false
  let fluxAvailable = false
  let fluxNodesAvailable = false
  let uploadFails = false
  let holdUpload = false
  let releaseUpload
  const interrupts = []
  const server = http.createServer(async (req, res) => {
    const url = new URL(req.url, 'http://localhost')
    res.setHeader('Content-Type', 'application/json')
    if (url.pathname === '/object_info/CheckpointLoaderSimple') {
      res.end(
        JSON.stringify({
          CheckpointLoaderSimple: {
            input: {
              required: {
                ckpt_name: [
                  fluxAvailable
                    ? ['fixture-sd.safetensors', 'flux1-dev-fp8.safetensors']
                    : ['fixture-sd.safetensors'],
                ],
              },
            },
          },
        }),
      )
    } else if (url.pathname === '/object_info/EmptySD3LatentImage') {
      res.end(
        JSON.stringify(
          fluxNodesAvailable ? { EmptySD3LatentImage: { input: {} } } : {},
        ),
      )
    } else if (url.pathname === '/object_info/FluxGuidance') {
      res.end(
        JSON.stringify(
          fluxNodesAvailable ? { FluxGuidance: { input: {} } } : {},
        ),
      )
    } else if (url.pathname === '/upload/image') {
      const chunks = []
      for await (const chunk of req) chunks.push(chunk)
      uploads.push(Buffer.concat(chunks))
      if (uploadFails) {
        res.writeHead(503)
        res.end('{}')
        return
      }
      if (holdUpload)
        await new Promise((resolve) => {
          releaseUpload = resolve
        })
      res.end(JSON.stringify({ name: 'uploaded-reference.png', subfolder: '' }))
    } else if (url.pathname === '/prompt') {
      let body = ''
      for await (const chunk of req) body += chunk
      const payload = JSON.parse(body)
      if (reject) {
        res.writeHead(400)
        res.end(JSON.stringify({ error: 'fixture rejection' }))
        return
      }
      submissions.push(payload)
      if (loseResponse) {
        req.socket.destroy()
        return
      }
      res.end(
        JSON.stringify({
          prompt_id: `fixture-${submissions.length}`,
          number: submissions.length,
          node_errors: {},
        }),
      )
    } else if (url.pathname.startsWith('/history/')) {
      if (hold) {
        res.end('{}')
        return
      }
      const id = url.pathname.split('/').at(-1)
      const n = Number(id.split('-').at(-1)) - 1
      const prompt = submissions[n].prompt
      const count =
        prompt['5']?.inputs.batch_size ??
        prompt['27']?.inputs.batch_size ??
        prompt['13']?.inputs.amount
      const outputId = Object.entries(submissions[n].prompt).find(
        ([, node]) => node.class_type === 'SaveImage',
      )?.[0]
      res.end(
        JSON.stringify({
          [id]: {
            status: {
              status_str: fail ? 'error' : 'success',
              completed: !fail,
            },
            outputs: {
              [outputId]: {
                images: Array.from({ length: count }, (_, index) => ({
                  filename: `fixture-${index}.png`,
                  subfolder: 'test',
                  type: 'output',
                })),
              },
            },
          },
        }),
      )
    } else if (url.pathname === '/view') {
      if (downloadFails) {
        res.writeHead(503)
        res.end('{}')
        return
      }
      res.setHeader('Content-Type', 'image/png')
      res.end(png)
    } else {
      if (url.pathname === '/interrupt' || url.pathname === '/queue')
        interrupts.push(url.pathname)
      res.writeHead(404)
      res.end('{}')
    }
  })
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve))
  const baseUrl = `http://127.0.0.1:${server.address().port}`
  const shot = {
    id: 'shot-01',
    title: '雨夜书店',
    description: '猫走过温暖的书店橱窗',
    duration: 5,
    characters: ['猫'],
    dialogue: '',
    camera: '中景缓慢推进',
    imagePrompt:
      'A cat outside a warm bookshop on a rainy night, cinematic light',
    videoPrompt: 'Slow push in toward the cat',
  }
  const storyboard = { shots: [shot] }
  const workflow = {
    schemaVersion: 1,
    id: 'media-fixture-workflow',
    name: '首帧闭环测试',
    viewport: { x: 0, y: 0, zoom: 1 },
    updatedAt: Date.now(),
    edges: [
      {
        id: 'storyboard-to-image',
        source: 'storyboard-fixture',
        target: 'image-fixture',
      },
      {
        id: 'image-to-video',
        source: 'image-fixture',
        target: 'video-fixture',
      },
      {
        id: 'video-to-timeline',
        source: 'video-fixture',
        target: 'timeline-fixture',
      },
    ],
    nodes: [
      {
        id: 'storyboard-fixture',
        kind: 'storyboard',
        label: '分镜导演',
        position: { x: 80, y: 80 },
        config: {
          text: '',
          providerId: '',
          instructions: '',
          temperature: 0.7,
          shotCount: 1,
          duration: 5,
        },
        output: {
          id: 'storyboard-version-1',
          kind: 'storyboard',
          value: storyboard,
          source: 'manual',
          createdAt: Date.now(),
        },
        stale: false,
      },
      {
        id: 'image-fixture',
        kind: 'image',
        label: '图片节点',
        position: { x: 420, y: 80 },
        config: {
          text: '',
          providerId: '',
          instructions: '',
          temperature: 0.7,
          shotCount: 1,
          duration: 5,
        },
        output: null,
        stale: false,
      },
      {
        id: 'video-fixture',
        kind: 'video',
        label: '视频节点',
        position: { x: 760, y: 80 },
        config: {
          text: '',
          providerId: '',
          instructions: '',
          temperature: 0.7,
          shotCount: 1,
          duration: 5,
        },
        output: null,
        stale: false,
      },
      {
        id: 'timeline-fixture',
        kind: 'timeline',
        label: '成片节点',
        position: { x: 1100, y: 80 },
        config: {
          text: '',
          providerId: '',
          instructions: '',
          temperature: 0.7,
          shotCount: 1,
          duration: 5,
        },
        output: null,
        stale: false,
      },
    ],
  }
  async function confirmStoryboard(value) {
    await page
      .locator('.react-flow__node')
      .filter({ hasText: '分镜导演' })
      .click()
    await page.getByRole('button', { name: '编辑结构化结果' }).click()
    await page
      .getByRole('textbox', { name: '结果 JSON' })
      .fill(JSON.stringify(value))
    await page.getByRole('button', { name: '校验并保存结果' }).click()
    await expect(
      page.getByRole('button', { name: '编辑结构化结果' }),
    ).toBeVisible()
  }
  async function openStudio() {
    await page.getByRole('button', { name: '首帧与素材', exact: true }).click()
    await expect(
      page.getByRole('heading', { name: '让分镜成为画面' }),
    ).toBeVisible()
  }
  async function generate() {
    await page.getByRole('button', { name: /生成 \d 张候选图/ }).click()
  }
  async function selectImageNode() {
    await page
      .locator('.canvas-area')
      .evaluate((element) =>
        element.scrollIntoView({ block: 'start', behavior: 'instant' }),
      )
    await page.getByRole('button', { name: '适应画布' }).click()
    await page
      .getByTestId('rf__node-image-fixture')
      .locator('.node-mark')
      .click()
  }
  const jobs = page.locator('.image-job-history article')
  try {
    await page.getByRole('button', { name: '工作流', exact: true }).click()
    await page.locator('input[type=file][accept=".json"]').setInputFiles({
      name: 'fixture.frame.json',
      mimeType: 'application/json',
      buffer: Buffer.from(JSON.stringify(workflow)),
    })
    await expect(page.getByRole('textbox', { name: '工作流名称' })).toHaveValue(
      '首帧闭环测试（导入）',
    )
    await confirmStoryboard(storyboard)
    await selectImageNode()
    await expect(page.getByText('已确认首帧 0 / 1')).toBeVisible()
    await page.getByRole('button', { name: '汇集已选首帧' }).click()
    await page.getByRole('button', { name: '开始执行' }).click()
    await expect(page.locator('.run-history > details').first()).toContainText(
      '等待首帧',
    )
    await page.getByRole('button', { name: '分镜故事板' }).click()
    await page.getByRole('button', { name: '制作首帧', exact: true }).click()
    await page.getByRole('button', { name: '本机 ComfyUI' }).click()
    const modelManager = page.locator('.comfy-model-manager')
    await modelManager.locator('summary').click()
    await expect(modelManager).toContainText('FLUX.1-dev FP8')
    await expect(modelManager).toContainText('comfy-models')
    await expect(
      modelManager.getByRole('button', { name: '开始下载' }),
    ).toBeDisabled()
    await modelManager
      .getByLabel('可选 ComfyUI 模型')
      .selectOption('flux1-depth-dev-lora')
    await expect(modelManager).toContainText('1.24 GB')
    await expect(modelManager).toContainText('FLUX.1-dev 非商业许可')
    await expect(
      modelManager.getByRole('button', { name: '开始下载' }),
    ).toBeDisabled()
    await modelManager
      .getByLabel('我已查看模型页面，并确认适用该模型的许可和下载体积')
      .check()
    await expect(
      modelManager.getByRole('button', { name: '开始下载' }),
    ).toBeEnabled()
    await page.screenshot({
      path: path.join(root, 'artifacts/desktop-comfy-model-manager.png'),
    })
    await expect(
      page.getByRole('textbox', { name: '生图正面提示词' }),
    ).toHaveValue(shot.imagePrompt)
    await page.getByRole('textbox', { name: 'ComfyUI 地址' }).fill(baseUrl)
    await page.getByRole('button', { name: '检测连接与模型' }).click()
    await expect(page.getByText('连接成功 · 1 个模型')).toBeVisible()
    await page.getByRole('spinbutton', { name: '候选数量' }).fill('2')
    await page.getByRole('spinbutton', { name: '随机种子 Seed' }).fill('42')
    await generate()
    await expect(jobs.first().getByText('已完成', { exact: true })).toBeVisible(
      { timeout: 20000 },
    )
    expect(submissions).toHaveLength(1)
    expect(submissions[0].prompt['6'].inputs.text).toBe(shot.imagePrompt)
    expect(submissions[0].prompt['3'].inputs.seed).toBe(42)
    await expect(page.locator('.asset-card')).toHaveCount(2)
    await page
      .getByRole('button', { name: '选为首帧', exact: true })
      .first()
      .click()
    await page.getByRole('button', { name: '确认使用此版本' }).click()
    await expect(page.locator('.first-frame-target')).toContainText(
      '已选定镜头首帧',
    )
    const firstFrame = await page.locator('.first-frame-target p').textContent()
    await selectImageNode()
    await expect(page.getByText('已确认首帧 1 / 1')).toBeVisible()
    await page.getByRole('button', { name: '汇集已选首帧' }).click()
    await page.getByRole('button', { name: '开始执行' }).click()
    await expect(page.locator('.node-inspector .output-preview')).toContainText(
      '1 个首帧版本',
    )
    await expect(page.locator('.node-inspector .output-preview')).toContainText(
      'shot-01',
    )
    await expect(
      page.locator('.node-inspector .output-preview img'),
    ).toBeVisible()
    await page.screenshot({
      path: path.join(root, 'artifacts/desktop-image-node.png'),
    })
    await openStudio()
    await page.getByRole('button', { name: '本机 ComfyUI' }).click()

    // Pause and resume: one POST only, even after a WebView reload.
    hold = true
    await generate()
    await expect(
      jobs.first().getByText('生成中', { exact: true }),
    ).toBeVisible()
    await jobs.first().getByRole('button', { name: '停止等待' }).click()
    await expect(
      jobs.first().getByText('待继续查询', { exact: true }),
    ).toBeVisible({ timeout: 10000 })
    expect(submissions).toHaveLength(2)
    await reloadFixtureProject(page)
    await page.getByRole('button', { name: '工作流', exact: true }).click()
    await openStudio()
    await page.getByRole('button', { name: '本机 ComfyUI' }).click()
    await expect(page.locator('.first-frame-target p')).toHaveText(firstFrame)
    hold = false
    await jobs.first().getByRole('button', { name: '继续查询原任务' }).click()
    await expect(jobs.first().getByText('已完成', { exact: true })).toBeVisible(
      { timeout: 15000 },
    )
    expect(submissions).toHaveLength(2)
    await expect(page.locator('.asset-card')).toHaveCount(4)
    await expect(page.locator('.first-frame-target p')).toHaveText(firstFrame)

    // Download failure retains prompt ID and resumes without another generation.
    downloadFails = true
    await generate()
    await expect(
      jobs.first().getByText('待继续查询', { exact: true }),
    ).toBeVisible({ timeout: 15000 })
    downloadFails = false
    await jobs.first().getByRole('button', { name: '继续查询原任务' }).click()
    await expect(jobs.first().getByText('已完成', { exact: true })).toBeVisible(
      { timeout: 15000 },
    )
    expect(submissions).toHaveLength(3)
    await expect(page.locator('.asset-card')).toHaveCount(6)

    // Both execution errors and validation rejection must be terminal, not successes.
    fail = true
    await generate()
    await expect(jobs.first().getByText('失败', { exact: true })).toBeVisible({
      timeout: 15000,
    })
    fail = false
    reject = true
    await generate()
    await expect(jobs).toHaveCount(5)
    await expect(jobs.first().getByText('失败', { exact: true })).toBeVisible({
      timeout: 15000,
    })
    reject = false
    loseResponse = true
    await generate()
    await expect(jobs).toHaveCount(6)
    await expect(
      jobs.first().getByText('提交结果未知', { exact: true }),
    ).toBeVisible({ timeout: 15000 })
    await expect(
      jobs.first().getByRole('button', { name: '继续查询原任务' }),
    ).toHaveCount(0)
    expect(submissions).toHaveLength(5)
    loseResponse = false
    await page.getByLabel('导入本地图片').setInputFiles({
      name: '导入参考图.png',
      mimeType: 'image/png',
      buffer: png,
    })
    await expect(page.locator('.asset-card')).toHaveCount(7)
    const dropZone = page.locator('.first-frame-target')
    // Keep both ends visible; moving across a scrolling container can cancel a native drag.
    await dropZone.evaluate((element) =>
      element.scrollIntoView({ block: 'start', behavior: 'instant' }),
    )
    const card = page
      .locator('.asset-card')
      .filter({ hasText: '导入参考图.png' })
    await expect(card).toHaveAttribute('draggable', 'true')
    // CDP pointer drags in WebView2 are unreliable; dispatch the browser drag
    // events to exercise the same asset-reference handler deterministically.
    await card.evaluate((source) => {
      const target = source.ownerDocument.querySelector('.first-frame-target')
      if (!target) throw new Error('Missing first-frame drop target')
      const view = source.ownerDocument.defaultView
      const dataTransfer = new view.DataTransfer()
      source.dispatchEvent(
        new view.DragEvent('dragstart', { bubbles: true, dataTransfer }),
      )
      target.dispatchEvent(
        new view.DragEvent('drop', { bubbles: true, dataTransfer }),
      )
    })
    await expect(page.getByRole('dialog')).toBeVisible()
    await page.getByRole('button', { name: '确认使用此版本' }).click()
    await expect(page.locator('.asset-card.is-selected')).toContainText(
      '导入参考图.png',
    )
    await expect(
      page.getByTestId('rf__node-image-fixture').getByText('待更新'),
    ).toBeVisible()
    await page.getByLabel('导入本地图片').setInputFiles({
      name: 'bad.png',
      mimeType: 'image/png',
      buffer: Buffer.from('not an image'),
    })
    await expect(page.getByRole('alert')).toContainText('仅支持 PNG')
    await page.getByRole('alert').getByRole('button', { name: '关闭' }).click()
    await page
      .locator('.image-studio-top')
      .evaluate((element) =>
        element.scrollIntoView({ block: 'start', behavior: 'instant' }),
      )
    await page.screenshot({
      path: path.join(root, 'artifacts/desktop-image-studio.png'),
    })

    // A new storyboard result must not inherit an old first-frame binding.
    await confirmStoryboard({
      shots: [{ ...shot, imagePrompt: 'New storyboard version' }],
    })
    await expect(page.locator('.first-frame-target')).toContainText(
      '等待选择首帧',
    )
    await selectImageNode()
    await expect(page.getByText('已确认首帧 0 / 1')).toBeVisible()
    await page.getByRole('button', { name: '汇集已选首帧' }).click()
    await page.getByRole('button', { name: '开始执行' }).click()
    await expect(page.locator('.run-history > details').first()).toContainText(
      '等待首帧',
    )
    await openStudio()
    await page.getByRole('button', { name: '本地素材库', exact: true }).click()
    await expect(page.locator('.asset-card')).toHaveCount(7)
    await page.getByLabel('角色名称').fill('小猫')
    await page
      .locator('.asset-card')
      .filter({ hasText: '导入参考图.png' })
      .getByRole('button', { name: '绑定为角色参考图' })
      .click()
    await expect(page.locator('.role-reference-list')).toContainText('小猫')
    await page.getByRole('button', { name: '本机 ComfyUI' }).click()
    await page.getByLabel('ComfyUI 工作流模式').selectOption('custom')
    const customGraph = {
      5: {
        class_type: 'EmptyLatentImage',
        inputs: { batch_size: '{{count}}' },
      },
      6: { class_type: 'CLIPTextEncode', inputs: { text: '{{positive}}' } },
      20: {
        class_type: 'SaveImage',
        inputs: { images: ['8', 0], filename_prefix: '{{output_prefix}}' },
      },
      10: { class_type: 'LoadImage', inputs: { image: '{{reference_image}}' } },
    }
    await page.getByLabel('导入 ComfyUI API 工作流 JSON').setInputFiles({
      name: 'custom-api.json',
      mimeType: 'application/json',
      buffer: Buffer.from(JSON.stringify(customGraph)),
    })
    await expect(page.getByLabel('SaveImage 输出节点 ID')).toHaveValue('20')
    await page.getByLabel('ComfyUI 角色参考图').selectOption({ index: 1 })
    await page.getByRole('spinbutton', { name: '候选数量' }).fill('1')
    await generate()
    await expect(jobs).toHaveCount(7)
    await expect(jobs.first().getByText('已完成', { exact: true })).toBeVisible(
      { timeout: 15000 },
    )
    expect(uploads).toHaveLength(1)
    expect(uploads[0].includes(png)).toBe(true)
    expect(submissions).toHaveLength(6)
    expect(submissions[5].prompt['10'].inputs.image).toBe(
      'uploaded-reference.png',
    )
    expect(submissions[5].prompt['6'].inputs.text).toBe(
      'New storyboard version',
    )
    expect(submissions[5].prompt['5'].inputs.batch_size).toBe(1)
    await expect(page.locator('.asset-card')).toHaveCount(8)
    await page
      .getByLabel('ComfyUI 工作流模式')
      .evaluate((element) =>
        element.scrollIntoView({ block: 'start', behavior: 'instant' }),
      )
    await page.screenshot({
      path: path.join(root, 'artifacts/desktop-custom-comfyui.png'),
      fullPage: true,
    })
    await page.getByLabel('ComfyUI 工作流模式').selectOption('flux')
    await expect(page.getByLabel('Checkpoint 模型')).toHaveValue(
      'flux1-dev-fp8.safetensors',
    )
    await generate()
    await expect(page.getByRole('alert')).toContainText('未识别 flux1-dev-fp8')
    expect(submissions).toHaveLength(6)
    fluxAvailable = true
    await page.getByRole('button', { name: '检测连接与模型' }).click()
    await expect(page.getByText('连接成功 · 2 个模型')).toBeVisible()
    await generate()
    await expect(jobs).toHaveCount(8)
    await expect(jobs.first()).toContainText('缺少 EmptySD3LatentImage')
    expect(submissions).toHaveLength(6)
    fluxNodesAvailable = true
    await generate()
    await expect(jobs).toHaveCount(9)
    await expect(jobs.first().getByText('已完成', { exact: true })).toBeVisible(
      { timeout: 15000 },
    )
    expect(submissions).toHaveLength(7)
    const flux = submissions[6].prompt
    expect(flux['27'].class_type).toBe('EmptySD3LatentImage')
    expect(flux['27'].inputs.width).toBe(1024)
    expect(flux['31'].inputs.cfg).toBe(1)
    expect(flux['31'].inputs.scheduler).toBe('simple')
    expect(flux['35'].class_type).toBe('FluxGuidance')
    expect(flux['30'].inputs.ckpt_name).toBe('flux1-dev-fp8.safetensors')
    expect(flux['33'].inputs.text).toBe('')

    // Built-in SD img2img uses an ordinary imported asset; no role binding is required.
    await page.getByLabel('ComfyUI 工作流模式').selectOption('standard')
    await expect(page.getByLabel('Checkpoint 模型')).toHaveValue(
      'fixture-sd.safetensors',
    )
    await page.getByLabel('导入本地图片').setInputFiles({
      name: '独立重绘参考图.png',
      mimeType: 'image/png',
      buffer: png,
    })
    await expect(
      page.locator('.asset-card').filter({ hasText: '独立重绘参考图.png' }),
    ).toBeVisible()
    const reference = await page.evaluate(async () => {
      const assets =
        await globalThis.__TAURI_INTERNALS__.invoke('list_image_assets')
      return assets.find((asset) => asset.name === '独立重绘参考图.png')
        .versionId
    })
    await page.getByLabel('本机图生图参考图').selectOption(reference)
    await page.getByLabel('图生图重绘幅度').fill('0.35')
    await page.getByLabel('宽度', { exact: true }).fill('512')
    await page.getByLabel('高度', { exact: true }).fill('768')
    await page.getByLabel('候选数量', { exact: true }).fill('2')
    await page.getByLabel('随机种子 Seed').fill('123')
    const selectedBefore = await page
      .locator('.first-frame-target')
      .textContent()
    const assetsBefore = await page.locator('.asset-card').count()
    let jobCount = await jobs.count()
    let submitted = submissions.length
    let uploaded = uploads.length

    // Rejected parameters and a missing source must fail before upload or generation.
    const invalid = await page.evaluate(
      async ({ reference, baseUrl }) => {
        const invoke = globalThis.__TAURI_INTERNALS__.invoke
        const saved = await invoke('image_settings')
        const request = {
          ...saved,
          baseUrl,
          preset: 'sd',
          checkpoint: 'fixture-sd.safetensors',
          workflowJson: '',
          outputNodeId: '',
          referenceVersionId: reference,
          denoise: 0.35,
        }
        const errors = []
        for (const overrides of [
          { denoise: 0 },
          { denoise: 1.01 },
          { checkpoint: '' },
          { referenceVersionId: '' },
          { referenceVersionId: 'missing-version' },
          { preset: 'flux1-dev-fp8', checkpoint: 'flux1-dev-fp8.safetensors' },
        ]) {
          try {
            await invoke('start_image_job', {
              request: { ...request, ...overrides },
            })
            errors.push('unexpected success')
          } catch (error) {
            errors.push(String(error))
          }
        }
        return errors
      },
      { reference, baseUrl },
    )
    expect(invalid).toHaveLength(6)
    expect(invalid.every((message) => message !== 'unexpected success')).toBe(
      true,
    )
    expect(submissions).toHaveLength(submitted)
    expect(uploads).toHaveLength(uploaded)
    await expect(jobs).toHaveCount(jobCount)

    // Upload failures precede /prompt and are known failures, not unknown generations.
    uploadFails = true
    await generate()
    await expect(jobs).toHaveCount(++jobCount)
    await expect(jobs.first().getByText('失败', { exact: true })).toBeVisible()
    expect(submissions).toHaveLength(submitted)
    expect(uploads).toHaveLength(++uploaded)
    uploadFails = false

    // Stopping while the reference uploads prevents the later generation POST.
    holdUpload = true
    await generate()
    await expect(jobs).toHaveCount(++jobCount)
    await expect.poll(() => typeof releaseUpload).toBe('function')
    await jobs.first().getByRole('button', { name: '停止等待' }).click()
    releaseUpload()
    releaseUpload = undefined
    holdUpload = false
    await expect(jobs.first().getByText('失败', { exact: true })).toBeVisible()
    await expect(jobs.first()).toContainText('尚未向 ComfyUI 发送生成请求')
    expect(submissions).toHaveLength(submitted)
    expect(uploads).toHaveLength(++uploaded)

    // A known img2img prompt survives WebView reload and is only polled on resume.
    hold = true
    await generate()
    await expect(jobs).toHaveCount(++jobCount)
    await expect(
      jobs.first().getByText('生成中', { exact: true }),
    ).toBeVisible()
    expect(submissions).toHaveLength(++submitted)
    expect(uploads).toHaveLength(++uploaded)
    const img2img = submissions.at(-1).prompt
    expect(img2img['5']).toBeUndefined()
    expect(img2img['10'].inputs.image).toBe('uploaded-reference.png')
    expect(img2img['11'].inputs).toMatchObject({ width: 512, height: 768 })
    expect(img2img['12'].class_type).toBe('VAEEncode')
    expect(img2img['13'].inputs.amount).toBe(2)
    expect(img2img['3'].inputs).toMatchObject({
      latent_image: ['13', 0],
      denoise: 0.35,
      seed: 123,
    })
    await jobs.first().getByRole('button', { name: '停止等待' }).click()
    await expect(
      jobs.first().getByText('待继续查询', { exact: true }),
    ).toBeVisible()
    await reloadFixtureProject(page)
    await page.getByRole('button', { name: '工作流', exact: true }).click()
    await openStudio()
    await page.getByRole('button', { name: '本机 ComfyUI' }).click()
    // The last strength is reused, but a new form never silently inherits a source image.
    await expect(page.getByLabel('本机图生图参考图')).toHaveValue('')
    await page.getByLabel('本机图生图参考图').selectOption(reference)
    await expect(page.getByLabel('图生图重绘幅度')).toHaveValue('0.35')
    await jobs.first().locator('details summary').click()
    await expect(jobs.first()).toContainText('图生图重绘')
    await expect(jobs.first()).toContainText('重绘幅度：0.35')
    hold = false
    await jobs.first().getByRole('button', { name: '继续查询原任务' }).click()
    await expect(jobs.first().getByText('已完成', { exact: true })).toBeVisible(
      { timeout: 15000 },
    )
    expect(submissions).toHaveLength(submitted)
    expect(uploads).toHaveLength(uploaded)
    await expect(page.locator('.first-frame-target')).toHaveText(selectedBefore)
    await page.getByRole('button', { name: '本地素材库', exact: true }).click()
    await expect(page.locator('.asset-card')).toHaveCount(assetsBefore + 2)

    // Unknown submissions remain unknown and cannot be resumed as a new generation.
    loseResponse = true
    await generate()
    await expect(jobs).toHaveCount(++jobCount)
    await expect(
      jobs.first().getByText('提交结果未知', { exact: true }),
    ).toBeVisible()
    await expect(
      jobs.first().getByRole('button', { name: '继续查询原任务' }),
    ).toHaveCount(0)
    expect(submissions).toHaveLength(++submitted)
    expect(uploads).toHaveLength(++uploaded)
    loseResponse = false

    // Clearing the reference restores the original text-to-image graph, regardless of strength.
    await page.getByLabel('本机图生图参考图').selectOption('')
    await generate()
    await expect(jobs).toHaveCount(++jobCount)
    await expect(jobs.first().getByText('已完成', { exact: true })).toBeVisible(
      { timeout: 15000 },
    )
    expect(submissions).toHaveLength(++submitted)
    expect(uploads).toHaveLength(uploaded)
    expect(submissions.at(-1).prompt['5'].class_type).toBe('EmptyLatentImage')
    expect(submissions.at(-1).prompt['3'].inputs.denoise).toBe(1)
    expect(submissions.at(-1).prompt['10']).toBeUndefined()

    // Batch submission retains the same immutable source and img2img parameters.
    await page.getByLabel('本机图生图参考图').selectOption(reference)
    await page.getByLabel('候选数量', { exact: true }).fill('1')
    await page.locator('.batch-submit summary').click()
    await page
      .getByRole('button', { name: '选择全部镜头', exact: true })
      .click()
    await page
      .getByRole('button', { name: '提交批量图片队列', exact: true })
      .click()
    await expect
      .poll(
        async () =>
          page.evaluate(async () => {
            const settings =
              await globalThis.__TAURI_INTERNALS__.invoke('image_settings')
            const batches = await globalThis.__TAURI_INTERNALS__.invoke(
              'list_image_batches',
              { workflowId: settings.context.workflowId },
            )
            return batches[0]?.status
          }),
        { timeout: 20000 },
      )
      .toBe('succeeded')
    expect(submissions).toHaveLength(++submitted)
    expect(uploads).toHaveLength(++uploaded)
    expect(submissions.at(-1).prompt['13'].inputs.amount).toBe(1)
    expect(submissions.at(-1).prompt['3'].inputs.denoise).toBe(0.35)
    expect(interrupts).toEqual([])
    console.log(
      'PASS: real native image IPC, built-in SD img2img and batch parameters, upload failure/cancellation, saved candidates and source isolation, resume without upload/resubmit, unknown-response safety, FLUX and custom graphs. Fixture images only; no AI inference.',
    )
  } catch (error) {
    await page.screenshot({
      path: path.join(root, 'artifacts/media-failure.png'),
      fullPage: true,
    })
    throw error
  } finally {
    releaseUpload?.()
    await new Promise((resolve) => server.close(resolve))
  }
}
