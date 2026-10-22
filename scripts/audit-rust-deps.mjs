// Read-only public advisory lookup; sends only public crate names and versions.
import { readFile, mkdir, writeFile } from 'node:fs/promises'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
const lock = await readFile(path.join(root, 'src-tauri/Cargo.lock'), 'utf8')
const packages = lock
  .split('[[package]]')
  .slice(1)
  .flatMap((block) => {
    const field = (name) =>
      block.match(new RegExp(`^${name} = "([^"]+)"$`, 'm'))?.[1]
    const source = field('source')
    if (source !== 'registry+https://github.com/rust-lang/crates.io-index')
      return []
    const name = field('name'),
      version = field('version')
    if (!name || !version)
      throw new Error('Unexpected Cargo.lock package format')
    return [{ package: { name, ecosystem: 'crates.io' }, version }]
  })
if (!packages.length)
  throw new Error('No crates.io dependencies parsed; audit is incomplete')
const findings = []
for (let start = 0; start < packages.length; start += 100) {
  let queries = packages.slice(start, start + 100)
  while (queries.length) {
    const response = await fetch('https://api.osv.dev/v1/querybatch', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ queries }),
      signal: AbortSignal.timeout(30000),
      redirect: 'error',
    })
    if (!response.ok)
      throw new Error(`Advisory lookup failed: HTTP ${response.status}`)
    const { results } = await response.json()
    if (!Array.isArray(results) || results.length !== queries.length)
      throw new Error('Incomplete advisory response')
    const next = []
    results.forEach((result, index) => {
      for (const vulnerability of result.vulns ?? [])
        findings.push({
          name: queries[index].package.name,
          version: queries[index].version,
          id: vulnerability.id,
        })
      if (result.next_page_token)
        next.push({ ...queries[index], page_token: result.next_page_token })
    })
    queries = next
  }
}
const report = {
  checkedAt: new Date().toISOString(),
  source: 'OSV public crates.io advisories',
  packages: packages.length,
  findings,
}
const output = path.join(
  root,
  'artifacts',
  `rust-advisories-${Date.now()}.json`,
)
await mkdir(path.dirname(output), { recursive: true })
await writeFile(output, JSON.stringify(report, null, 2), { flag: 'wx' })
console.log(JSON.stringify(report, null, 2))
console.log(`Report: ${output}`)
if (findings.length) process.exitCode = 1
