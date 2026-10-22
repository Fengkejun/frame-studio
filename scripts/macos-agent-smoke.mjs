// Real Tauri engine + loopback protocol fixtures; not a WKWebView UI automation test.
import assert from 'node:assert/strict'
import { spawn, execFileSync } from 'node:child_process'
import {
  mkdir,
  mkdtemp,
  readFile,
  rename,
  stat,
  symlink,
  writeFile,
} from 'node:fs/promises'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { setTimeout as delay } from 'node:timers/promises'
import { createAgentFixture } from './agent-smoke.mjs'
import { createSpeechFixture } from './speech-media-smoke.mjs'

if (process.platform !== 'darwin')
  throw new Error('This driver requires macOS.')
const root = fileURLToPath(new URL('../', import.meta.url))
await mkdir(path.join(root, 'artifacts'), { recursive: true })
const profile = await mkdtemp(path.join(root, 'artifacts/macos-agent-'))
const toolDirectory = path.join(profile, 'tools')
await mkdir(toolDirectory)
const target = `${process.arch === 'arm64' ? 'aarch64' : 'x86_64'}-apple-darwin`
for (const tool of ['ffmpeg', 'ffprobe']) {
  const bundled = path.join(root, `src-tauri/binaries/${tool}-${target}`)
  await stat(bundled)
  await symlink(bundled, path.join(toolDirectory, tool))
}
const originalPath = process.env.PATH
process.env.PATH = `${toolDirectory}${path.delimiter}${originalPath}`
if (!process.argv.includes('--skip-build')) {
  const build = spawn(
    'npm',
    [
      'run',
      'tauri',
      '--',
      'build',
      '--debug',
      '--no-bundle',
      '--features',
      'native-smoke',
    ],
    { cwd: root, stdio: 'inherit' },
  )
  assert.equal(
    await new Promise((resolve) => build.once('exit', resolve)),
    0,
    'Tauri test build failed',
  )
}
const fixture = await createAgentFixture(root)
const speech = await createSpeechFixture(root)
const provider = {
  id: 'macos-native-fixture',
  name: '本机流程测试（模拟服务）',
  kind: 'openai',
  baseUrl: fixture.url,
  model: 'fixture-director',
  hasKey: false,
}
const config = {
  providerId: provider.id,
  video: {
    region: 'singapore',
    resolution: '480P',
    wulusai: {
      baseUrl: fixture.relay.baseUrl,
      model: 'grok-imagine-video-1.5-lite',
      mode: 'text',
      ratio: null,
      budgetReservationMicroUsd: 500000,
    },
  },
  image: {
    baseUrl: fixture.cloud.baseUrl,
    model: 'gpt-image-2',
    size: '1536x1024',
    quality: 'low',
    budgetReservationMicroUsd: 250000,
  },
  budgetMicroUsd: 1000000,
  autoSearchSkills: false,
}
const request = {
  goal: '创作12秒雨夜邮差与小猫的治愈动漫，自动完成剧本、首帧、分镜和视频。',
  config,
  referenceVersionId: null,
  parentId: null,
  scriptOnly: false,
}
const results = {}
let child
async function stop() {
  if (!child || child.exitCode !== null || child.signalCode !== null) return
  child.kill('SIGTERM')
  await Promise.race([
    new Promise((resolve) => child.once('exit', resolve)),
    delay(3000),
  ])
  if (child.exitCode === null && child.signalCode === null) {
    child.kill('SIGKILL')
    await new Promise((resolve) => child.once('exit', resolve))
  }
}
async function stage(phase, stageRequest = request, sessionId = null) {
  await writeFile(
    path.join(profile, 'native-agent-test.json'),
    JSON.stringify({
      phase,
      provider,
      request: stageRequest,
      speechBase: speech.baseUrl,
      sessionId,
    }),
  )
  let output = ''
  child = spawn(path.join(root, 'src-tauri/target/debug/frame-studio'), [], {
    cwd: root,
    env: {
      ...process.env,
      // The application must find prepared tools without test PATH assistance.
      PATH: originalPath,
      FRAME_STUDIO_TEST_DATA_DIR: profile,
      FRAME_STUDIO_NATIVE_SMOKE: '1',
    },
    stdio: ['ignore', 'pipe', 'pipe'],
  })
  child.on('error', (error) => {
    output += error.message
  })
  child.stdout.on('data', (data) => {
    output = (output + data).slice(-8000)
  })
  child.stderr.on('data', (data) => {
    output = (output + data).slice(-8000)
  })
  try {
    const deadline = Date.now() + 80000
    while (Date.now() < deadline) {
      const report = await readFile(
        path.join(profile, 'native-agent-report.json'),
        'utf8',
      ).catch(() => null)
      if (report) {
        await rename(
          path.join(profile, 'native-agent-report.json'),
          path.join(profile, `${phase}-report.json`),
        )
        const parsed = JSON.parse(report)
        assert.equal(parsed.ok, true, `${phase}: ${parsed.error}\n${output}`)
        results[phase] = parsed.result
        console.log(
          `PASS native stage: ${phase} (${parsed.result.session?.status ?? 'preflight-blocked'})`,
        )
        return parsed.result
      }
      if (child.exitCode !== null || child.signalCode !== null)
        throw new Error(
          `${phase}: application exited without a report\n${output}`,
        )
      await delay(100)
    }
    throw new Error(`${phase}: timed out\n${output}`)
  } finally {
    await stop()
  }
}
try {
  fixture.cloud.setImage(
    await readFile(path.join(root, 'src-tauri/icons/128x128@2x.png')),
  )
  fixture.setUseImage(true)
  const full = await stage('full')
  assert.equal(full.session.status, 'succeeded', full.session.message)
  await stage('history', request, full.session.id)
  const historyCheck = await stage('history-check', request, full.session.id)
  assert.equal(historyCheck.session.history.title, '原生历史管理验证')
  assert.equal(historyCheck.session.history.pinned, false)
  assert.equal(historyCheck.session.history.archivedAt, null)
  assert.equal(historyCheck.session.history.deletedAt, null)
  assert.equal(historyCheck.purgedAfterRestart, true)
  assert.equal(fixture.requests.length, 3)
  assert.equal(fixture.cloud.requests.length, 1)
  assert.equal(fixture.relay.requests.length, 1)
  assert.ok(full.session.referenceVersionId)
  assert.match(
    fixture.relay.requests[0].payload.input_reference,
    /^data:image\/jpeg;base64,/,
  )
  assert.equal(speech.requests.length, 1)
  assert.equal(speech.requests[0].body.voice, 'Sulafat')
  assert.equal(speech.requests[0].body.response_format, 'wav')
  assert.equal(full.export.status, 'succeeded')
  assert.equal(full.tools.ready, true)
  assert.ok(full.export.coverPath)
  assert.ok((await stat(full.session.outputPath)).size > 100)
  const metadata = JSON.parse(
    execFileSync(
      'ffprobe',
      [
        '-v',
        'error',
        '-show_streams',
        '-show_format',
        '-of',
        'json',
        full.export.outputPath,
      ],
      { encoding: 'utf8' },
    ),
  )
  assert.ok(
    metadata.streams.some(
      (s) => s.codec_name === 'h264' && s.width === 1280 && s.height === 720,
    ),
  )
  assert.ok(metadata.streams.some((s) => s.codec_name === 'aac'))
  assert.ok(Math.abs(Number(metadata.format.duration) - 12) < 0.15)
  execFileSync('ffmpeg', [
    '-v',
    'error',
    '-i',
    full.export.outputPath,
    '-f',
    'null',
    '-',
  ])
  await writeFile(
    path.join(profile, 'final-media-metadata.json'),
    JSON.stringify(metadata, null, 2),
  )
  fixture.setUseImage(false)
  const textConfig = structuredClone(config)
  textConfig.image = null
  textConfig.video.wulusai.model = 'minimax-h3'
  const textRequest = { ...request, config: textConfig }
  const revised = await stage('modify', {
    ...textRequest,
    goal: '把结尾改成小猫主动回信，先只改剧本与分镜。',
    parentId: full.session.id,
    scriptOnly: true,
  })
  assert.equal(revised.session.status, 'succeeded', revised.session.message)
  const previous = JSON.parse(fixture.requests[3].messages[1].content).previous
  for (const req of fixture.requests.slice(4, 6))
    assert.deepEqual(JSON.parse(req.messages[1].content).previous, previous)
  assert.equal(revised.workflow.nodes[1].output.value.title, '星光回信')
  assert.equal(
    revised.workflow.nodes[2].output.value.shots[1].dialogue,
    '这是我写给你的回信。',
  )
  assert.equal(fixture.relay.requests.length, 1)
  const low = await stage('low-budget', {
    ...textRequest,
    config: { ...textConfig, budgetMicroUsd: 10000 },
  })
  assert.equal(low.readiness.ready, false)
  assert.match(low.startError, /预算/)
  assert.equal(fixture.relay.requests.length, 1)
  const missingKey = await stage('missing-key', textRequest)
  assert.equal(missingKey.readiness.ready, false)
  assert.match(missingKey.startError, /API Key/)
  assert.equal(
    fixture.relay.requests.length,
    1,
    'Missing key must not submit video',
  )
  fixture.relay.setMode('lost')
  const lost = await stage('lost', textRequest)
  assert.equal(lost.session.status, 'paused')
  assert.equal(
    fixture.relay.requests.length,
    2,
    'Unknown submission was repeated',
  )
  fixture.relay.setMode('success')
  fixture.relay.setClip(
    await readFile(path.join(root, 'tests/fixtures/clip.mp4')),
  )
  const short = await stage('short', textRequest)
  assert.equal(short.session.status, 'paused')
  assert.ok(
    short.session.videoVersionId,
    'Short video must be retained for inspection',
  )
  fixture.restoreClip()
  fixture.relay.setMode('hold')
  const held = await stage('hold', textRequest)
  assert.match(held.duplicateError, /已有 Agent/)
  assert.match(held.editError, /Agent 正在制作/)
  assert.match(held.providerEditError, /Agent 正在使用模型连接/)
  assert.match(held.providerRemoveError, /Agent 正在使用模型连接/)
  const submissions = fixture.relay.requests.length
  fixture.relay.setMode('success')
  const resumed = await stage('resume', textRequest, held.session.id)
  assert.equal(resumed.session.status, 'succeeded', resumed.session.message)
  assert.equal(resumed.session.videoJobId, held.session.videoJobId)
  assert.equal(
    fixture.relay.requests.length,
    submissions,
    'Recovery submitted a new paid job',
  )
  await writeFile(
    path.join(profile, 'summary.json'),
    JSON.stringify(
      {
        mode: 'native-engine-loopback-fixtures',
        results,
        mediaRequests: {
          image: fixture.cloud.requests.length,
          video: fixture.relay.requests.length,
          speech: speech.requests.length,
        },
      },
      null,
      2,
    ),
  )
  console.log(
    `PASS: native creation → image → video → speech → subtitles → 720p MP4, revision, budget, uncertainty, short result, restart recovery.\nArtifacts: ${profile}`,
  )
} finally {
  await stop()
  await Promise.all([fixture.close(), speech.close()])
  console.log(`Native test profile: ${profile}`)
}
