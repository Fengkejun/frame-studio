import { spawn, execFileSync } from 'node:child_process'
import { access, mkdir, mkdtemp, readFile, writeFile } from 'node:fs/promises'
import net from 'node:net'
import { createServer } from 'node:http'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { setTimeout as delay } from 'node:timers/promises'
import { chromium, expect } from '@playwright/test'
import { testMedia } from './media-smoke.mjs'
import { prepareMediaFixtures } from './prepare-media-fixtures.mjs'
import { createCloudFixture, testCloudMedia } from './cloud-media-smoke.mjs'
import { testLiveCloud } from './live-cloud-smoke.mjs'
import { testLiveComfy } from './live-comfy-smoke.mjs'
import { testLiveWorkflow } from './live-workflow-smoke.mjs'
import { createVideoFixture, testVideoMedia } from './video-media-smoke.mjs'
import { testTimelineMedia } from './timeline-media-smoke.mjs'
import { testFilmReview } from './film-review-smoke.mjs'
import { testSequenceVideo } from './sequence-video-smoke.mjs'
import { createSpeechFixture } from './speech-media-smoke.mjs'
import { createTranscriptionFixture } from './subtitle-media-smoke.mjs'
import { testTransitions } from './transitions-media-smoke.mjs'
import { testLocalVideo } from './local-video-smoke.mjs'
import { testImageBatches } from './image-batch-smoke.mjs'
import { testVideoBatches } from './video-batch-smoke.mjs'
import { testStorage } from './storage-smoke.mjs'
import { testBackups } from './backups-smoke.mjs'
import {
  createVideoRelayFixture,
  testVideoRelay,
} from './video-relay-smoke.mjs'

// Exercise the built app and real IPC, using an isolated WebView2 profile.
if (process.platform !== 'win32') {
  throw new Error('This native smoke test requires Windows / WebView2.')
}
const root = fileURLToPath(new URL('../', import.meta.url))
const executable = path.join(root, 'src-tauri/target/debug/frame-studio.exe')
await access(executable).catch(() => {
  throw new Error('Build first: npm run tauri -- build --debug --no-bundle')
})
const artifacts = path.join(root, 'artifacts')
await mkdir(artifacts, { recursive: true })
const profile = await mkdtemp(path.join(artifacts, 'webview-test-'))
await writeFile(
  path.join(profile, 'mai-voices.md'),
  '| Voice ID | Locale | Language | Gender | Supported models | Supported styles |\n| `en-US-Harper` | `en-US` | English | Female | `MAI-Voice-2.1`, `MAI-Voice-2.1-Flash` | `neutral` |\n| `zh-CN-Harper` | `zh-CN` | Chinese | Female | `MAI-Voice-2.1`, `MAI-Voice-2.1-Flash` | `neutral` |',
)
const backupDirectory = await mkdtemp(path.join(artifacts, 'backup-test-'))
const comfyModelsDir = path.join(profile, 'comfy-models')
await mkdir(comfyModelsDir)
const port = await new Promise((resolve, reject) => {
  const server = net.createServer()
  server.on('error', reject)
  server.listen(0, '127.0.0.1', () => {
    const address = server.address()
    server.close(() => resolve(address.port))
  })
})
const endpoint = `http://127.0.0.1:${port}`
const cloudFixture = await createCloudFixture(root)
const videoFixture = await createVideoFixture(root)
const videoRelayFixture = await createVideoRelayFixture(root)
await prepareMediaFixtures(root)
const speechFixture = await createSpeechFixture(root)
const transcriptionFixture = await createTranscriptionFixture(root)
const installedModels = new Set(['fixture-model:latest'])
const textServer = createServer(async (request, response) => {
  if (request.url === '/api/pull' && request.method === 'POST') {
    let body = ''
    for await (const chunk of request) body += chunk
    const model = JSON.parse(body).model
    response.writeHead(200, { 'Content-Type': 'application/x-ndjson' })
    response.write(JSON.stringify({ status: 'pulling manifest' }) + '\n')
    response.write(
      JSON.stringify({ status: 'downloading', completed: 50, total: 100 }) +
        '\n',
    )
    installedModels.add(model)
    response.end(JSON.stringify({ status: 'success' }) + '\n')
    return
  }
  if (request.url !== '/api/tags') {
    response.writeHead(404).end()
    return
  }
  response.writeHead(200, { 'Content-Type': 'application/json' })
  response.end(
    JSON.stringify({
      models: [...installedModels].map((name) => ({ name, size: 1024 })),
    }),
  )
})
await new Promise((resolve) => textServer.listen(0, '127.0.0.1', resolve))
const textAddress = textServer.address()
const textUrl = `http://127.0.0.1:${textAddress.port}`
const app = spawn(executable, [], {
  windowsHide: true,
  stdio: ['ignore', 'ignore', 'pipe'],
  env: {
    ...process.env,
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}`,
    WEBVIEW2_USER_DATA_FOLDER: profile,
    FRAME_STUDIO_TEST_DATA_DIR: profile,
    FRAME_STUDIO_TEST_BACKUP_DIRECTORY: backupDirectory,
    FRAME_STUDIO_TEST_COMFY_MODELS_DIR: comfyModelsDir,
    FRAME_STUDIO_TEST_WAN_URL: videoFixture.url,
    FRAME_STUDIO_TEST_EXPORT_PATH: path.join(profile, 'finished.mp4'),
    FRAME_STUDIO_TEST_VIDEO_PATH: path.join(profile, 'import-video.mp4'),
    FRAME_STUDIO_TEST_PROJECT_BUNDLE_PATH: path.join(
      profile,
      'project.framepack',
    ),
  },
})
let launchError
let stderr = ''
app.on('error', (error) => {
  launchError = error
})
app.stderr.on('data', (chunk) => {
  stderr = (stderr + chunk.toString()).slice(-6000)
})
let browser
try {
  const deadline = Date.now() + 30000
  let ready = false
  while (Date.now() < deadline) {
    if (launchError) throw launchError
    if (app.exitCode !== null)
      throw new Error(`Native app exited (${app.exitCode}): ${stderr}`)
    try {
      const response = await fetch(`${endpoint}/json/version`, {
        signal: AbortSignal.timeout(1000),
      })
      if (response.ok) {
        ready = true
        break
      }
    } catch {
      /* WebView is still starting. */
    }
    await delay(300)
  }
  if (!ready)
    throw new Error(`WebView2 debug endpoint did not start: ${stderr}`)
  browser = await chromium.connectOverCDP(endpoint)
  await expect
    .poll(() => browser.contexts().flatMap((context) => context.pages()).length)
    .toBeGreaterThan(0)
  const page = browser.contexts().flatMap((context) => context.pages())[0]
  const errors = []
  page.on('pageerror', (error) => errors.push(error.message))
  page.on('console', (message) => {
    if (message.type() === 'error') errors.push(message.text())
  })
  await expect(page.getByRole('status')).toHaveText('桌面连接正常', {
    timeout: 15000,
  })
  await page.getByRole('button', { name: '工作台', exact: true }).click()
  await expect(
    page.getByRole('heading', { name: '开始制作前，检查创作工具' }),
  ).toBeVisible()
  await expect(
    page.locator('.setup-card').filter({ hasText: '本机 MP4 合成' }),
  ).toContainText('本机合成工具可用', { timeout: 15000 })
  await expect(page.locator('.details-list')).toContainText('windows / x86_64')
  await expect(page.locator('.details-list')).toContainText('0.1.0')
  await page.getByRole('button', { name: '重新检查连接' }).click()
  await expect(page.getByRole('status')).toHaveText('桌面连接正常')
  await page.screenshot({ path: path.join(artifacts, 'desktop-native.png') })
  await page.getByRole('button', { name: '设置', exact: true }).click()
  await page.getByRole('radio', { name: /浅色/ }).check()
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'light')
  await page.reload()
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'light')
  await expect(page.getByRole('status')).toHaveText('桌面连接正常')
  await page.getByRole('button', { name: '工作流', exact: true }).click()
  await expect(page.getByRole('heading', { name: '工作流画布' })).toBeVisible()
  await expect(page.getByRole('button', { name: '▶ 运行工作流' })).toBeEnabled()
  await page.getByRole('button', { name: '模型连接', exact: true }).click()
  await expect(
    page.getByRole('heading', { name: /让每位 Agent/ }),
  ).toBeVisible()
  await testMedia(page, root)
  await testLiveComfy(page, root)
  await testCloudMedia(page, cloudFixture)
  await testLiveCloud(page, root)
  await testVideoMedia(page, root, videoFixture)
  await testVideoRelay(page, videoRelayFixture)
  await testTimelineMedia(
    page,
    root,
    profile,
    speechFixture,
    transcriptionFixture,
  )
  await testFilmReview(page, profile)
  await testSequenceVideo(page, root, profile, videoRelayFixture)
  await testTransitions(page, root, profile, videoFixture)
  await testLocalVideo(page, root, profile)
  await testImageBatches(page, root)
  const videoBatches = await testVideoBatches(page, root, videoFixture)
  console.log(
    `Video batches verified: ${videoBatches.batches} queues, ${videoBatches.submissions} submissions`,
  )
  await testStorage(page, root, profile)
  await testBackups(page, profile, backupDirectory)
  await page.getByRole('button', { name: '工作流', exact: true }).click()
  await page.getByRole('button', { name: '导出项目包' }).click()
  await expect
    .poll(
      async () => {
        const notice = await page.locator('.save-state').textContent()
        const error = await page.locator('.workflow-error').allTextContents()
        return error.join('；') || notice
      },
      { timeout: 30000 },
    )
    .toContain('项目包已保存：')
  const projectBundle = path.join(profile, 'project.framepack')
  expect((await readFile(projectBundle)).subarray(0, 4).toString('hex')).toBe(
    '504b0304',
  )
  const duplicateImport = await page.evaluate(async () => {
    try {
      await globalThis.__TAURI_INTERNALS__.invoke('import_project_bundle')
      return ''
    } catch (error) {
      return String(error)
    }
  })
  expect(duplicateImport).toContain('已存在')
  await page.getByRole('button', { name: '模型连接', exact: true }).click()
  await page.getByLabel('连接名称').fill('本地文本测试')
  await page.getByLabel('API 根地址').fill(`${textUrl}/api`)
  await page.getByRole('button', { name: '刷新已安装模型' }).click()
  await expect(
    page.getByRole('button', { name: /fixture-model:latest.*GB/ }),
  ).toBeVisible()
  await page.getByRole('button', { name: /fixture-model:latest.*GB/ }).click()
  await expect(page.getByLabel('模型 ID')).toHaveValue('fixture-model:latest')
  await page.getByLabel('模型 ID').fill('fixture-new:latest')
  await page.getByRole('button', { name: '下载当前模型 ID' }).click()
  await expect(
    page.getByText('模型下载完成。保存连接后即可在画布中使用。'),
  ).toBeVisible()
  await expect(
    page.getByRole('button', { name: /fixture-new:latest.*GB/ }),
  ).toBeVisible()
  await page.getByLabel('模型 ID').fill('fixture-model')
  await page.getByRole('button', { name: '保存连接' }).click()
  await expect(page.getByText('连接已保存。', { exact: false })).toBeVisible()
  await page.getByRole('button', { name: '工作台', exact: true }).click()
  const textStep = page.locator('.setup-card').filter({ hasText: '故事与分镜' })
  await expect(textStep).toContainText('已保存 1 个文本连接')
  await textStep.getByRole('button', { name: '检测模型' }).click()
  await expect(textStep).toContainText('连接正常，已找到配置的模型', {
    timeout: 15000,
  })
  await testLiveWorkflow(page)
  for (const file of ['studio.sqlite', 'studio.sqlite-wal']) {
    const bytes = await readFile(path.join(profile, file)).catch(() => null)
    if (bytes) expect(bytes.includes(Buffer.from('fixture-key'))).toBe(false)
    if (bytes)
      expect(bytes.includes(Buffer.from('fixture-speech-key'))).toBe(false)
    if (bytes)
      expect(bytes.includes(Buffer.from('fixture-transcription-key'))).toBe(
        false,
      )
    if (bytes)
      expect(bytes.includes(Buffer.from('fixture-wan-key'))).toBe(false)
  }
  expect(errors).toEqual([])
  console.log(
    'PASS: native Windows app, embedded assets, real Rust IPC, retry and persistent theme.',
  )
} catch (error) {
  const failedPage = browser?.contexts()[0]?.pages()[0]
  if (failedPage)
    await writeFile(
      path.join(root, 'artifacts/desktop-smoke-failure.json'),
      JSON.stringify(
        await failedPage.evaluate(() => ({
          viewport: globalThis.document
            .querySelector('.react-flow__viewport')
            ?.getAttribute('style'),
          nodes: [
            ...globalThis.document.querySelectorAll('.react-flow__node'),
          ].map((n) => ({
            id: n.getAttribute('data-id'),
            style: n.getAttribute('style'),
            rect: n.getBoundingClientRect().toJSON(),
            visibility: globalThis.getComputedStyle(n).visibility,
          })),
          canvas: globalThis.document
            .querySelector('.canvas-area')
            ?.getBoundingClientRect()
            .toJSON(),
        })),
        null,
        2,
      ),
    ).catch(() => {})
  await browser
    ?.contexts()[0]
    ?.pages()[0]
    ?.screenshot({
      path: path.join(root, 'artifacts/desktop-smoke-failure.png'),
    })
    .catch(() => {})
  console.error(
    `Native app exit=${app.exitCode}; stderr=${stderr || '(empty)'}`,
  )
  throw error
} finally {
  await browser?.close()
  await cloudFixture.close()
  await videoFixture.close()
  await videoRelayFixture.close()
  await speechFixture.close()
  await transcriptionFixture.close()
  await new Promise((resolve) => textServer.close(resolve))
  if (app.pid && app.exitCode === null) {
    execFileSync('taskkill', ['/PID', String(app.pid), '/T', '/F'], {
      windowsHide: true,
      stdio: 'ignore',
    })
  }
}
