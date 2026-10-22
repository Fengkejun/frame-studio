import { expect, test } from '@playwright/test'

test('Chinese global menu navigates and editing preserves selection in controlled text', async ({
  page,
}) => {
  await page.goto('/')
  await page.locator('.topbar').click({ button: 'right' })
  const menu = page.getByRole('menu', { name: '快捷操作' })
  await menu.getByRole('menuitem', { name: '打开灵感创作' }).click()
  const input = page.getByLabel('告诉 Agent 你的创作需求')
  await input.fill('小猫在屋顶看星星')
  await input.evaluate((element: HTMLTextAreaElement) => {
    element.focus()
    element.setSelectionRange(0, 2)
  })
  await input.dispatchEvent('contextmenu', { clientX: 400, clientY: 600 })
  await expect(
    menu.getByRole('menuitem', { name: '复制', exact: true }),
  ).toBeEnabled()
  await menu.getByRole('menuitem', { name: '剪切', exact: true }).click()
  await expect(input).toHaveValue('在屋顶看星星')
  await input.press('Shift+F10')
  await menu.getByRole('menuitem', { name: '全选', exact: true }).click()
  expect(
    await input.evaluate(
      (element: HTMLTextAreaElement) =>
        element.selectionEnd! - element.selectionStart!,
    ),
  ).toBe(6)
})

test('canvas context actions target the right-clicked node, support undo and stay within viewport', async ({
  page,
}) => {
  await page.goto('/')
  await page.getByRole('button', { name: '工作流', exact: true }).click()
  const nodes = page.locator('.react-flow__node')
  await nodes.nth(1).click({ button: 'right' })
  const menu = page.getByRole('menu', { name: '节点操作' })
  await expect(
    menu.getByRole('menuitem', { name: '运行此节点' }),
  ).toBeDisabled()
  await menu.getByRole('menuitem', { name: '创建节点副本' }).click()
  await expect(nodes).toHaveCount(7)
  await expect(nodes.filter({ hasText: '故事编剧 副本' })).toHaveCount(1)
  await page
    .locator('.react-flow__pane')
    .dispatchEvent('contextmenu', { clientX: 1358, clientY: 898 })
  const canvas = page.getByRole('menu', { name: '画布操作' })
  const bounds = (await canvas.boundingBox())!
  expect(bounds.x + bounds.width).toBeLessThanOrEqual(1352)
  expect(bounds.y + bounds.height).toBeLessThanOrEqual(892)
  await canvas.getByRole('menuitem', { name: '撤销画布修改' }).click()
  await expect(nodes).toHaveCount(6)
})
