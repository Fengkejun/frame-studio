import assert from 'node:assert/strict'
import { mkdtemp, readFile, rm } from 'node:fs/promises'
import os from 'node:os'
import path from 'node:path'
import { test } from 'node:test'
import { captureNativeDiagnostics } from './native-smoke-diagnostics.mjs'

test('native smoke diagnostics tolerate crashed renderers and closed pages', async () => {
  const directory = await mkdtemp(path.join(os.tmpdir(), 'frame-diagnostics-'))
  try {
    const page = {
      evaluate: async () => {
        throw new Error('Target crashed')
      },
      screenshot: async () => {
        throw new Error('Target closed')
      },
    }
    await captureNativeDiagnostics(page, directory)
    const saved = JSON.parse(
      await readFile(
        path.join(directory, 'desktop-smoke-failure.json'),
        'utf8',
      ),
    )
    assert.match(saved.diagnosticError, /Target crashed/)
    await captureNativeDiagnostics(undefined, directory)
    await captureNativeDiagnostics(page, path.join(directory, 'missing'))
  } finally {
    await rm(directory, { recursive: true, force: true })
  }
})

test('native smoke diagnostics retain successful layout information', async () => {
  const directory = await mkdtemp(path.join(os.tmpdir(), 'frame-diagnostics-'))
  try {
    const layout = { viewport: 'transform', nodes: [{ id: 'story' }] }
    await captureNativeDiagnostics(
      { evaluate: async () => layout, screenshot: async () => {} },
      directory,
    )
    assert.deepEqual(
      JSON.parse(
        await readFile(
          path.join(directory, 'desktop-smoke-failure.json'),
          'utf8',
        ),
      ),
      layout,
    )
  } finally {
    await rm(directory, { recursive: true, force: true })
  }
})
