import { writeFile } from 'node:fs/promises'
import path from 'node:path'

// A crashed renderer cannot evaluate JavaScript. Diagnostics must never replace
// the original test failure with an error from the diagnostic collector itself.
export async function captureNativeDiagnostics(page, directory) {
  if (!page) return
  let diagnostic
  try {
    diagnostic = await page.evaluate(() => ({
      viewport: globalThis.document
        .querySelector('.react-flow__viewport')
        ?.getAttribute('style'),
      nodes: [...globalThis.document.querySelectorAll('.react-flow__node')].map(
        (node) => ({
          id: node.getAttribute('data-id'),
          style: node.getAttribute('style'),
          rect: node.getBoundingClientRect().toJSON(),
          visibility: globalThis.getComputedStyle(node).visibility,
        }),
      ),
      canvas: globalThis.document
        .querySelector('.canvas-area')
        ?.getBoundingClientRect()
        .toJSON(),
    }))
  } catch (error) {
    diagnostic = { diagnosticError: String(error) }
  }
  await writeFile(
    path.join(directory, 'desktop-smoke-failure.json'),
    JSON.stringify(diagnostic, null, 2),
  ).catch(() => {})
  await page
    .screenshot({ path: path.join(directory, 'desktop-smoke-failure.png') })
    .catch(() => {})
}
