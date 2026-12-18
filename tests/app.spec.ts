import { expect, test } from '@playwright/test'

test('browser preview opens the editable workflow canvas without fabricating native execution', async ({
  page,
}) => {
  const errors: string[] = []
  page.on('pageerror', (error) => errors.push(error.message))
  await page.goto('/')
  await expect(page.getByRole('heading', { level: 1 })).toContainText(
    '从一个想法',
  )
  await expect(page.getByRole('status')).toHaveText('浏览器预览')
  await expect(
    page.getByRole('button', { name: '重新检查连接' }),
  ).toBeDisabled()
  await page.getByRole('button', { name: '工作流', exact: true }).click()
  await expect(page.getByRole('heading', { name: '工作流画布' })).toBeVisible()
  await expect(
    page.getByRole('button', { name: '▶ 自动编剧与拆镜' }),
  ).toBeDisabled()
  await expect(page.getByRole('heading', { name: '故事编剧' })).toBeVisible()
  await expect(page.getByRole('button', { name: '自动排版' })).toBeVisible()
  await expect(page.getByRole('button', { name: '适应画布' })).toBeVisible()
  await expect(page.getByText('图片生成 · 尚未接入')).toBeVisible()
  await page.getByRole('button', { name: '打开下方视频工作流' }).click()
  await expect(page.getByText('逐镜头视频制作')).toBeVisible()
  await expect(page.getByText('先生成分镜，再逐镜头准备视频。')).toBeVisible()
  await expect(page.getByText(/任务会逐镜头提交至本机 ComfyUI/)).toBeVisible()
  await page.getByRole('button', { name: '提示词助手' }).click()
  await expect(page.getByRole('heading', { name: '工作流画布' })).toBeVisible()
  await page.screenshot({
    path: 'artifacts/workspace-dark.png',
    fullPage: true,
  })
  await page.setViewportSize({ width: 960, height: 640 })
  expect(
    await page.evaluate(
      () => document.documentElement.scrollWidth <= innerWidth,
    ),
  ).toBe(true)
  expect(errors).toEqual([])
})

test('ComfyUI local connection is exposed without claiming media generation is ready', async ({
  page,
}) => {
  await page.goto('/')
  await page.getByRole('button', { name: '模型连接', exact: true }).click()
  await expect(
    page.getByRole('heading', { name: 'ComfyUI 本地媒体服务' }),
  ).toBeVisible()
  await expect(page.getByLabel('本地 API 地址')).toHaveValue(
    'http://127.0.0.1:8188',
  )
  await expect(page.getByLabel('API 根地址')).toHaveValue(
    'http://localhost:11434/api',
  )
  await expect(
    page.getByRole('button', { name: '获取模型列表' }),
  ).toBeDisabled()
  await expect(page.getByText(/输入 API Key 获取模型列表/)).toBeVisible()
  await expect(
    page.getByRole('button', { name: '测试本地服务' }),
  ).toBeDisabled()
  await expect(page.getByLabel('ComfyUI API 工作流模板')).toBeVisible()
  await expect(
    page.getByRole('heading', { name: '设备检测与模型建议' }),
  ).toBeVisible()
  await expect(
    page.getByRole('button', { name: '自动检测设备' }),
  ).toBeDisabled()
  await expect(
    page.getByRole('link', { name: '前往 ComfyUI 官方安装器' }),
  ).toHaveAttribute('href', 'https://comfy.org/download')
  await expect(
    page.getByRole('link', { name: '下载官方 Wan 2.1 视频工作流（1.3B）' }),
  ).toHaveAttribute(
    'href',
    'https://github.com/Comfy-Org/workflow_templates/raw/refs/heads/main/templates/text_to_video_wan.json',
  )
  await expect(page.getByText(/总计约 9.8 GB/)).toBeVisible()
  await expect(page.getByText(/本机视频文件下载、素材预览/)).toBeVisible()
})

test('theme selection survives a reload and system preference updates live', async ({
  page,
}) => {
  await page.goto('/')
  await page.getByRole('button', { name: '设置', exact: true }).click()
  await page.getByRole('radio', { name: /浅色/ }).check()
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'light')
  await page.reload()
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'light')
  await page.getByRole('button', { name: '设置', exact: true }).click()
  await expect(page.getByRole('radio', { name: /浅色/ })).toBeChecked()
  await page.screenshot({
    path: 'artifacts/settings-light.png',
    fullPage: true,
  })
  await page.getByRole('radio', { name: /跟随系统/ }).check()
  await page.emulateMedia({ colorScheme: 'dark' })
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark')
  await page.emulateMedia({ colorScheme: 'light' })
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'light')
})

test('unavailable preference storage does not crash the app', async ({
  page,
}) => {
  await page.addInitScript(() => {
    Storage.prototype.getItem = () => {
      throw new DOMException('Storage blocked', 'SecurityError')
    }
    Storage.prototype.setItem = () => {
      throw new DOMException('Storage blocked', 'SecurityError')
    }
  })
  await page.goto('/')
  await page.getByRole('button', { name: '设置', exact: true }).click()
  await page.getByRole('radio', { name: /浅色/ }).check()
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'light')
  await expect(page.getByRole('alert')).toContainText('无法保存偏好')
})

test('browser canvas persists graph edits and rejects native execution honestly', async ({
  page,
}) => {
  await page.goto('/')
  await page.getByRole('button', { name: '工作流', exact: true }).click()
  await page.getByRole('textbox', { name: '工作流名称' }).fill('雨夜书店分镜')
  await page.getByRole('button', { name: '提示词助手' }).click()
  await expect(page.getByRole('heading', { name: '提示词助手' })).toBeVisible()
  await expect(page.getByText('已保存到本机')).toBeVisible()
  await page.reload()
  await page.getByRole('button', { name: '工作流', exact: true }).click()
  await expect(page.getByRole('textbox', { name: '工作流名称' })).toHaveValue(
    '雨夜书店分镜',
  )
  await expect(
    page.getByRole('button', { name: '▶ 自动编剧与拆镜' }),
  ).toBeDisabled()
})
