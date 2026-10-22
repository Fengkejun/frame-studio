import { expect, test, type Page } from '@playwright/test'
import type { Session } from '../src/features/agent/api'

const fixtureKey = 'frame-studio.history-test'
async function setup(page: Page, idle = false) {
  await page.addInitScript(
    ({ key, idle }) => {
      const provider = {
        id: 'p',
        name: '测试文本连接',
        kind: 'openai' as const,
        baseUrl: 'https://example.invalid/v1',
        model: 'fixture-text',
        hasKey: false,
      }
      const makeSession = (
        id: string,
        goal: string,
        status: string,
        createdAt: number,
      ): Session => ({
        id,
        workflowId: `workflow-${id}`,
        request: {
          goal,
          config: {
            providerId: 'p',
            video: null,
            image: null,
            budgetMicroUsd: 2000000,
            autoSearchSkills: false,
          },
          referenceVersionId: null,
          parentId: null,
          scriptOnly: true,
        },
        provider,
        status,
        message: '测试记录',
        plan: null,
        events: [],
        cursor: 0,
        imageJobId: null,
        videoJobId: null,
        videoVersionId: null,
        referenceVersionId: null,
        outputPath: null,
        createdAt,
        updatedAt: createdAt,
        history: {
          title: null,
          pinned: false,
          archivedAt: null,
          deletedAt: null,
        },
      })
      const initial = [
        makeSession(
          'running',
          '正在制作的短片',
          idle ? 'succeeded' : 'running',
          3,
        ),
        makeSession('sunrise', '小机器人日出', 'succeeded', 2),
        makeSession('cat', '雨夜小猫', 'paused', 1),
      ]
      if (!localStorage.getItem(key))
        localStorage.setItem(key, JSON.stringify(initial))
      const records = () => JSON.parse(localStorage.getItem(key)!) as Session[]
      const calls: string[] = []
      Object.assign(globalThis, {
        isTauri: true,
        historyFixtureCalls: calls,
        historyFixtureReject: false,
        __TAURI_INTERNALS__: {
          invoke: async (
            command: string,
            args: Record<string, unknown> = {},
          ) => {
            calls.push(command)
            if (command === 'get_app_info')
              return {
                name: 'Frame Studio',
                version: '0.1.0',
                platform: 'fixture',
                architecture: 'fixture',
              }
            if (command === 'list_providers') return [provider]
            if (
              command === 'get_agent_config' ||
              command === 'get_default_workflow'
            )
              return null
            if (command === 'list_agent_sessions') return records()
            if (command === 'check_agent_readiness')
              return {
                ready: false,
                checks: [
                  {
                    label: '视频模型',
                    status: 'error',
                    message: '尚未保存当前视频服务的 API Key',
                  },
                ],
              }
            if (command === 'batch_agent_history') {
              if (
                (globalThis as unknown as { historyFixtureReject: boolean })
                  .historyFixtureReject
              )
                throw new Error('测试：批量操作失败')
              const ids = args.ids as string[]
              const sessions = records()
              if (
                args.confirmed !== true ||
                ids.some(
                  (id) =>
                    !sessions.find((s) => s.id === id)?.history?.deletedAt,
                )
              )
                throw new Error('批量目标无效')
              const next =
                args.action === 'purge'
                  ? sessions.filter((s) => !ids.includes(s.id))
                  : sessions.map((s) =>
                      ids.includes(s.id)
                        ? { ...s, history: { ...s.history!, deletedAt: null } }
                        : s,
                    )
              localStorage.setItem(key, JSON.stringify(next))
              return ids
            }
            // Deliberately stale metadata in progress polls must not undo a rename.
            if (command === 'get_agent_session')
              return initial.find((s) => s.id === args.id)
            if (command === 'purge_agent_history') {
              if (
                (globalThis as unknown as { historyFixtureReject: boolean })
                  .historyFixtureReject
              )
                throw new Error('测试：彻底删除失败')
              if (args.confirmed !== true) throw new Error('必须确认')
              const sessions = records()
              if (!sessions.find((s) => s.id === args.id)?.history?.deletedAt)
                throw new Error('仅可删除回收记录')
              localStorage.setItem(
                key,
                JSON.stringify(sessions.filter((s) => s.id !== args.id)),
              )
              return
            }
            if (command === 'update_agent_history') {
              if (
                (globalThis as unknown as { historyFixtureReject: boolean })
                  .historyFixtureReject
              )
                throw new Error('测试：历史保存失败')
              const sessions = records()
              const session = sessions.find((s) => s.id === args.id)!
              const history = session.history!
              switch (args.action) {
                case 'rename':
                  history.title = String(args.title).trim()
                  break
                case 'pin':
                  history.pinned = true
                  break
                case 'unpin':
                  history.pinned = false
                  break
                case 'archive':
                  history.archivedAt = 100
                  break
                case 'unarchive':
                  history.archivedAt = null
                  break
                case 'trash':
                  history.deletedAt = 200
                  break
                case 'restore':
                  history.deletedAt = null
                  break
                default:
                  throw new Error('Unexpected history action')
              }
              localStorage.setItem(key, JSON.stringify(sessions))
              return session
            }
            if (command.startsWith('list_')) return []
            if (command.startsWith('save_') || command.startsWith('set_'))
              return
            throw new Error(`Unexpected fixture command: ${command}`)
          },
        },
      })
    },
    { key: fixtureKey, idle },
  )
  await page.goto('/')
  await expect(
    page.getByRole('complementary', { name: '创作会话' }),
  ).toBeVisible()
}
const row = (page: Page, title: string) =>
  page.locator('.agent-history-item').filter({ hasText: title })
async function menu(page: Page, title: string) {
  await row(page, title).click({ button: 'right' })
  const menu = page.getByRole('menu', { name: '创作操作' })
  await expect(menu).toBeVisible()
  return menu
}

test('Chinese context menu renames, pins, searches and persists without submitting generation', async ({
  page,
}, testInfo) => {
  await setup(page)
  const context = await menu(page, '雨夜小猫')
  await page.screenshot({
    path: testInfo.outputPath('history-context-menu.png'),
  })
  await context.getByRole('menuitem', { name: '重命名', exact: true }).click()
  const dialog = page.getByRole('dialog', { name: '重命名创作', exact: true })
  await dialog.getByLabel('创作名称').fill('   ')
  await expect(dialog.getByRole('button', { name: '保存名称' })).toBeDisabled()
  await dialog.getByLabel('创作名称').fill('小猫的星光来信')
  await dialog.getByRole('button', { name: '保存名称' }).click()
  await expect(dialog).not.toBeVisible()
  await expect(row(page, '小猫的星光来信')).toBeVisible()
  await (
    await menu(page, '小猫的星光来信')
  )
    .getByRole('menuitem', { name: '置顶', exact: true })
    .click()
  await expect(page.locator('.agent-history-item').first()).toContainText(
    '小猫的星光来信',
  )
  await page.getByLabel('搜索创作历史').fill('雨夜')
  await expect(page.locator('.agent-history-item')).toHaveCount(1)
  await expect(row(page, '小猫的星光来信')).toBeVisible()
  await page.reload()
  await expect(page.locator('.agent-history-item').first()).toContainText(
    '置顶 · 小猫的星光来信',
  )
  const saved = await page.evaluate(
    (key) => JSON.parse(localStorage.getItem(key)!) as Session[],
    fixtureKey,
  )
  expect(saved.find((s) => s.id === 'cat')!.request.goal).toBe('雨夜小猫')
  const calls = await page.evaluate(
    () =>
      (globalThis as unknown as { historyFixtureCalls: string[] })
        .historyFixtureCalls,
  )
  expect(
    calls.some((c) =>
      /^(start_agent|resume_agent|start_video_job|start_cloud_image_job)$/.test(
        c,
      ),
    ),
  ).toBe(false)
})

test('archive, trash confirmation and recovery preserve the previous category', async ({
  page,
}) => {
  await setup(page)
  await row(page, '雨夜小猫').click()
  await (
    await menu(page, '雨夜小猫')
  )
    .getByRole('menuitem', { name: '归档', exact: true })
    .click()
  await expect(row(page, '雨夜小猫')).toHaveCount(0)
  await page.getByRole('button', { name: /^已归档/ }).click()
  await row(page, '雨夜小猫').click()
  await expect(page.getByLabel('告诉 Agent 你的创作需求')).toBeDisabled()
  await (
    await menu(page, '雨夜小猫')
  )
    .getByRole('menuitem', { name: '删除', exact: true })
    .click()
  const dialog = page.getByRole('dialog', { name: '删除创作记录' })
  await expect(dialog).toContainText('不删除关联项目、剧本、分镜或媒体文件')
  await dialog.getByRole('button', { name: '取消', exact: true }).click()
  await expect(row(page, '雨夜小猫')).toBeVisible()
  await (
    await menu(page, '雨夜小猫')
  )
    .getByRole('menuitem', { name: '删除', exact: true })
    .click()
  await dialog.getByRole('button', { name: '移入最近删除' }).click()
  await expect(row(page, '雨夜小猫')).toHaveCount(0)
  await page.getByRole('button', { name: /^最近删除/ }).click()
  await (
    await menu(page, '雨夜小猫')
  )
    .getByRole('menuitem', { name: '恢复记录' })
    .click()
  await expect(row(page, '雨夜小猫')).toHaveCount(0)
  await page.getByRole('button', { name: /^已归档/ }).click()
  await (
    await menu(page, '雨夜小猫')
  )
    .getByRole('menuitem', { name: '取消归档' })
    .click()
  await page.getByRole('button', { name: /^创作历史/ }).click()
  await expect(row(page, '雨夜小猫')).toBeVisible()
  await page.reload()
  await expect(row(page, '雨夜小猫')).toBeVisible()
})

test('context menu supports keyboard, viewport edges and running-task protection', async ({
  page,
}) => {
  await setup(page)
  const item = row(page, '正在制作的短片')
  await item.focus()
  await item.press('Shift+F10')
  const context = page.getByRole('menu', { name: '创作操作' })
  await expect(context.getByRole('menuitem', { name: '重命名' })).toBeFocused()
  await expect(
    context.getByRole('menuitem', { name: '归档', exact: true }),
  ).toBeDisabled()
  await expect(
    context.getByRole('menuitem', { name: '删除', exact: true }),
  ).toBeDisabled()
  await page.keyboard.press('ArrowDown')
  await expect(
    context.getByRole('menuitem', { name: '置顶', exact: true }),
  ).toBeFocused()
  await page.keyboard.press('Escape')
  await expect(context).not.toBeVisible()
  await expect(item).toBeFocused()
  await item.dispatchEvent('contextmenu', { clientX: 1358, clientY: 898 })
  await expect(context).toBeVisible()
  const bounds = (await context.boundingBox())!
  expect(bounds.x + bounds.width).toBeLessThanOrEqual(1352)
  expect(bounds.y + bounds.height).toBeLessThanOrEqual(892)
  await context.getByRole('menuitem', { name: '重命名' }).click()
  await page.getByLabel('创作名称', { exact: true }).fill('运行中的新名称')
  await page.getByRole('button', { name: '保存名称' }).click()
  await expect(row(page, '运行中的新名称')).toBeVisible()
  await expect
    .poll(() =>
      page.evaluate(
        () =>
          (
            globalThis as unknown as { historyFixtureCalls: string[] }
          ).historyFixtureCalls.filter((c) => c === 'get_agent_session').length,
      ),
    )
    .toBeGreaterThan(1)
  await expect(row(page, '运行中的新名称')).toBeVisible()
})

test('save failures keep the record and show the error inside the dialog', async ({
  page,
}) => {
  await setup(page)
  await page.evaluate(() => {
    ;(
      globalThis as unknown as { historyFixtureReject: boolean }
    ).historyFixtureReject = true
  })
  await (
    await menu(page, '雨夜小猫')
  )
    .getByRole('menuitem', { name: '删除', exact: true })
    .click()
  const dialog = page.getByRole('dialog', { name: '删除创作记录' })
  await dialog.getByRole('button', { name: '移入最近删除' }).click()
  await expect(dialog.getByRole('alert')).toContainText('历史保存失败')
  await expect(dialog).toBeVisible()
  await dialog.getByRole('button', { name: '取消', exact: true }).click()
  await expect(row(page, '雨夜小猫')).toBeVisible()
})

test('permanent deletion requires confirmation, survives reload and preserves other records', async ({
  page,
}, testInfo) => {
  await setup(page, true)
  const initialMenu = await menu(page, '雨夜小猫')
  await expect(
    initialMenu.getByRole('menuitem', { name: '彻底删除' }),
  ).toHaveCount(0)
  await initialMenu.getByRole('menuitem', { name: '删除', exact: true }).click()
  await page.getByRole('button', { name: '移入最近删除' }).click()
  await page.getByRole('button', { name: /^最近删除/ }).click()
  await row(page, '雨夜小猫').click()
  await (
    await menu(page, '雨夜小猫')
  )
    .getByRole('menuitem', { name: '彻底删除' })
    .click()
  const dialog = page.getByRole('dialog', {
    name: '彻底删除创作记录',
    exact: true,
  })
  const confirm = dialog.getByRole('button', { name: '彻底删除', exact: true })
  await expect(confirm).toBeDisabled()
  await expect(dialog).toContainText(
    '关联项目、剧本、分镜、媒体文件和云端任务保留',
  )
  await page.screenshot({
    path: testInfo.outputPath('permanent-delete-confirmation.png'),
  })
  await dialog.getByRole('button', { name: '取消', exact: true }).click()
  await expect(row(page, '雨夜小猫')).toBeVisible()
  await (
    await menu(page, '雨夜小猫')
  )
    .getByRole('menuitem', { name: '彻底删除' })
    .click()
  await dialog.getByRole('checkbox').check()
  // Failure must keep the dialog and underlying record available for retry.
  await page.evaluate(() => {
    Object.assign(globalThis, { historyFixtureReject: true })
  })
  await confirm.click()
  await expect(dialog.getByRole('alert')).toContainText('彻底删除失败')
  await expect(row(page, '雨夜小猫')).toHaveCount(1)
  await page.evaluate(() => {
    Object.assign(globalThis, { historyFixtureReject: false })
  })
  await confirm.click()
  await expect(dialog).not.toBeVisible()
  await expect(row(page, '雨夜小猫')).toHaveCount(0)
  await expect(page.getByLabel('告诉 Agent 你的创作需求')).toBeEnabled()
  await page.reload()
  await expect(row(page, '小机器人日出')).toBeVisible()
  await page.getByRole('button', { name: /^最近删除/ }).click()
  await expect(row(page, '雨夜小猫')).toHaveCount(0)
  const saved = await page.evaluate(
    (key) => JSON.parse(localStorage.getItem(key)!) as Session[],
    fixtureKey,
  )
  expect(saved.map((s) => s.id)).toEqual(['running', 'sunrise'])
})

test('permanent deletion is unavailable while an Agent is running', async ({
  page,
}) => {
  await setup(page)
  await (
    await menu(page, '雨夜小猫')
  )
    .getByRole('menuitem', { name: '删除', exact: true })
    .click()
  await page.getByRole('button', { name: '移入最近删除' }).click()
  await page.getByRole('button', { name: /^最近删除/ }).click()
  const context = await menu(page, '雨夜小猫')
  await expect(
    context.getByRole('menuitem', { name: '彻底删除' }),
  ).toBeDisabled()
  await expect(
    context.getByRole('menuitem', { name: '恢复记录' }),
  ).toBeEnabled()
})

test('trash batch actions include filtered records and keep all records on failure', async ({
  page,
}) => {
  await setup(page, true)
  for (const title of ['雨夜小猫', '小机器人日出']) {
    await (
      await menu(page, title)
    )
      .getByRole('menuitem', { name: '删除', exact: true })
      .click()
    await page.getByRole('button', { name: '移入最近删除' }).click()
  }
  await page.getByRole('button', { name: /^最近删除/ }).click()
  await page.getByLabel('搜索创作历史').fill('雨夜')
  await page.getByRole('button', { name: '一键恢复' }).click()
  const restore = page.getByRole('dialog', { name: '恢复全部记录' })
  await expect(restore).toContainText('全部 2 条记录')
  await restore.getByRole('button', { name: '恢复 2 条记录' }).click()
  await page.getByRole('button', { name: /^创作历史/ }).click()
  await page.getByLabel('搜索创作历史').fill('')
  await expect(row(page, '雨夜小猫')).toBeVisible()
  await expect(row(page, '小机器人日出')).toBeVisible()
  for (const title of ['雨夜小猫', '小机器人日出']) {
    await (
      await menu(page, title)
    )
      .getByRole('menuitem', { name: '删除', exact: true })
      .click()
    await page.getByRole('button', { name: '移入最近删除' }).click()
  }
  await page.getByRole('button', { name: /^最近删除/ }).click()
  await page.getByRole('button', { name: '清空最近删除…', exact: true }).click()
  const purge = page.getByRole('dialog', { name: '清空最近删除', exact: true })
  await expect(
    purge.getByRole('button', { name: '彻底删除 2 条记录' }),
  ).toBeDisabled()
  await purge.getByRole('checkbox').check()
  await page.evaluate(() =>
    Object.assign(globalThis, { historyFixtureReject: true }),
  )
  await purge.getByRole('button', { name: '彻底删除 2 条记录' }).click()
  await expect(purge.getByRole('alert')).toContainText('批量操作失败')
  await expect(page.locator('.agent-history-item')).toHaveCount(2)
  await page.evaluate(() =>
    Object.assign(globalThis, { historyFixtureReject: false }),
  )
  await purge.getByRole('button', { name: '彻底删除 2 条记录' }).click()
  await expect(page.locator('.agent-history-item')).toHaveCount(0)
  await page.reload()
  await expect(page.locator('.agent-history-item')).toHaveCount(1)
})

test('readiness blocks generation and explains how to fix setup', async ({
  page,
}) => {
  await setup(page, true)
  await page.getByLabel('新建 Agent 创作').click()
  await page.getByLabel('告诉 Agent 你的创作需求').fill('制作一段小猫动画')
  await page.getByRole('button', { name: '开始分集创作' }).click()
  await expect(page.locator('.agent-readiness')).toContainText('API Key')
  await expect(
    page
      .locator('.agent-readiness')
      .getByRole('button', { name: '打开模型设置' }),
  ).toBeVisible()
  const calls = await page.evaluate(
    () =>
      (globalThis as unknown as { historyFixtureCalls: string[] })
        .historyFixtureCalls,
  )
  expect(calls).toContain('check_agent_readiness')
  expect(calls).not.toContain('start_agent')
})
