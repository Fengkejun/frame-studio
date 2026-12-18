import { create } from 'zustand'
import * as api from '@/features/workflow/api'
import type { AssetRecord } from '@/shared/schemas/workflow'

export interface AssetStoreState {
  assets: AssetRecord[]
  loading: boolean
  error: string
  filter: api.AssetFilter

  setFilter: (patch: Partial<api.AssetFilter>) => void
  loadAssets: (override?: api.AssetFilter) => Promise<void>
  saveAsset: (
    input: Parameters<typeof api.saveAssetBytes>[0],
  ) => Promise<AssetRecord>
  updateMeta: (
    update: Parameters<typeof api.updateAssetMeta>[0],
  ) => Promise<AssetRecord>
  removeAsset: (id: string) => Promise<void>
}

export const useAssetStore = create<AssetStoreState>((set, get) => ({
  assets: [],
  loading: false,
  error: '',
  filter: {},

  setFilter: (patch) =>
    set((state) => ({ filter: { ...state.filter, ...patch } })),

  loadAssets: async (override) => {
    const activeFilter = override ?? get().filter
    set({ loading: true, error: '' })
    try {
      const assets = await api.listAssets(activeFilter)
      set({ assets, loading: false })
    } catch (e: unknown) {
      set({ error: api.errorMessage(e), loading: false })
    }
  },

  saveAsset: async (input) => {
    const saved = await api.saveAssetBytes(input)
    set((state) => ({ assets: [saved, ...state.assets] }))
    return saved
  },

  updateMeta: async (update) => {
    const updated = await api.updateAssetMeta(update)
    set((state) => ({
      assets: state.assets.map((a) => (a.id === updated.id ? updated : a)),
    }))
    return updated
  },

  removeAsset: async (id) => {
    await api.deleteAsset(id)
    set((state) => ({
      assets: state.assets.filter((a) => a.id !== id),
    }))
  },
}))
