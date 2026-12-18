/**
 * Настройки страницы новой вкладки. У страницы нет моста к ядру, поэтому
 * они живут в localStorage этой страницы (origin encrypt://newtab).
 * Всё прочитанное проверяется: повреждённые данные заменяются значениями по умолчанию.
 */
import { isHex } from '../theme/color'
import { PALETTES, type PaletteId } from '../theme/palette'
import type { ThemeSettings } from '../theme/theme'
import { DEFAULT_ENGINE, ENGINES, type EngineId } from './engines'
import { resolveInput } from './input'
import { DEFAULT_SITES, MAX_SITES, type Site } from './sites'

export type WallpaperId = 'none' | 'aurora' | 'dusk' | 'mist' | 'custom'
export const WALLPAPERS: readonly { id: Exclude<WallpaperId, 'custom'>; name: string }[] = [
  { id: 'none', name: 'Без обоев' },
  { id: 'aurora', name: 'Сияние' },
  { id: 'dusk', name: 'Сумерки' },
  { id: 'mist', name: 'Дымка' },
]

export interface NewTabSettings {
  engine: EngineId
  showSites: boolean
  sites: Site[]
  wallpaper: WallpaperId
}

export const STORAGE_KEY = 'encrypt.newtab.v1'

export function defaultSettings(): NewTabSettings {
  return {
    engine: DEFAULT_ENGINE,
    showSites: true,
    sites: DEFAULT_SITES.map((s) => ({ ...s })),
    wallpaper: 'aurora',
  }
}

const WALLPAPER_IDS = new Set<string>(['none', 'aurora', 'dusk', 'mist', 'custom'])

function validSite(value: unknown): value is Site {
  if (!value || typeof value !== 'object') return false
  const s = value as Record<string, unknown>
  return (
    typeof s.id === 'string' &&
    typeof s.title === 'string' &&
    typeof s.url === 'string' &&
    resolveInput(s.url)?.kind === 'url' &&
    (s.color === null || (typeof s.color === 'string' && isHex(s.color)))
  )
}

/** Разбирает сохранённые настройки; всё неизвестное или повреждённое — по умолчанию. */
export function parseSettings(raw: string | null): NewTabSettings {
  const base = defaultSettings()
  if (!raw) return base
  let data: unknown
  try {
    data = JSON.parse(raw)
  } catch {
    return base
  }
  if (!data || typeof data !== 'object') return base
  const d = data as Record<string, unknown>
  return {
    engine: ENGINES.some((e) => e.id === d.engine) ? (d.engine as EngineId) : base.engine,
    showSites: typeof d.showSites === 'boolean' ? d.showSites : base.showSites,
    sites: Array.isArray(d.sites) ? d.sites.filter(validSite).slice(0, MAX_SITES) : base.sites,
    wallpaper: typeof d.wallpaper === 'string' && WALLPAPER_IDS.has(d.wallpaper) ? (d.wallpaper as WallpaperId) : base.wallpaper,
  }
}

export function loadSettings(storage: Pick<Storage, 'getItem'> = localStorage): NewTabSettings {
  try {
    return parseSettings(storage.getItem(STORAGE_KEY))
  } catch {
    return defaultSettings() // localStorage недоступен
  }
}

export function saveSettings(settings: NewTabSettings, storage: Pick<Storage, 'setItem'> = localStorage) {
  try {
    storage.setItem(STORAGE_KEY, JSON.stringify(settings))
  } catch {
    /* переполнение или запрет — настройки просто не сохранятся */
  }
}

/**
 * Тема из адреса страницы. Моста к ядру нет, поэтому ядро может передать тему
 * параметрами: encrypt://newtab/?palette=blue&mode=dark&accent=%2322c55e
 */
export function themeFromQuery(search: string): Partial<ThemeSettings> {
  const params = new URLSearchParams(search)
  const out: Partial<ThemeSettings> = {}
  const mode = params.get('mode')
  if (mode === 'dark' || mode === 'light' || mode === 'system') out.mode = mode
  const palette = params.get('palette')
  if (PALETTES.some((p) => p.id === palette)) out.palette = palette as PaletteId
  const accent = params.get('accent')
  if (accent && isHex(accent)) out.customAccent = accent.startsWith('#') ? accent : `#${accent}`
  if (params.get('power') === 'saving') out.powerSaving = true
  return out
}
