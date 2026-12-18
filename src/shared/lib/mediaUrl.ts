import { isDesktop } from './desktop'

const ASSET_ID_RE = /^[a-zA-Z0-9-]{1,128}$/

/**
 * Resolves a local asset ID to a safe `media://` URL handled by the Tauri URI scheme protocol.
 * On Windows WebView2, custom schemes are mapped to `http://<scheme>.localhost/<path>`.
 */
export function mediaAssetUrl(assetId: string): string | null {
  if (!isDesktop || !ASSET_ID_RE.test(assetId)) return null
  const isWindows =
    typeof navigator !== 'undefined' &&
    navigator.userAgent.toLowerCase().includes('windows')
  return isWindows
    ? `http://media.localhost/${assetId}`
    : `media://localhost/${assetId}`
}
