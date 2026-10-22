import { mkdtemp, copyFile, readdir } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { execFileSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
const temporary = await mkdtemp(path.join(tmpdir(), 'frame-studio-icons-'))
const cli = path.join(root, 'node_modules/@tauri-apps/cli/tauri.js')
for (const platform of ['windows', 'macos']) {
  const output = path.join(temporary, platform)
  execFileSync(
    process.execPath,
    [cli, 'icon', `assets/app-icon-${platform}.svg`, '-o', output],
    { cwd: root, stdio: 'inherit' },
  )
  if (platform === 'windows') {
    for (const entry of await readdir(output, { withFileTypes: true })) {
      if (
        entry.isFile() &&
        (entry.name.endsWith('.png') || entry.name === 'icon.ico')
      )
        await copyFile(
          path.join(output, entry.name),
          path.join(root, 'src-tauri/icons', entry.name),
        )
    }
  } else {
    await copyFile(
      path.join(output, 'icon.icns'),
      path.join(root, 'src-tauri/icons/icon.icns'),
    )
    await copyFile(
      path.join(output, 'icon.png'),
      path.join(root, 'src-tauri/icons/icon-macos.png'),
    )
  }
}
console.log(`Desktop icons regenerated. Intermediate assets: ${temporary}`)
