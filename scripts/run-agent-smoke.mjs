if (process.platform === 'darwin') {
  await import('./macos-agent-smoke.mjs')
} else if (process.platform === 'win32') {
  await import('./native-agent-smoke.mjs')
} else {
  throw new Error('Native Agent smoke currently supports macOS and Windows.')
}
