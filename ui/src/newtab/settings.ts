/**
 * Настройки страницы новой вкладки. Моста к ядру у неё нет:
 * - поисковик, тема, обои и показ сайтов хранит ядро и передаёт в адресе страницы;
 *   меняются они в настройках браузера;
 * - набор сайтов хранит сама страница, в localStorage (origin encrypt://newtab).
 * Всё прочитанное проверяется: повреждённые данные заменяются значениями по умолчанию.
 */
import { isHex } from '../theme/color'
import { resolveInput } from './input'
import { DEFAULT_SITES, MAX_SITES, type Site } from './sites'

export type WallpaperId = 'none' | 'aurora' | 'dusk' | 'mist' | 'custom'

/** Вид страницы: хранит ядро (`NewTabSettings`, crates/core/src/new_tab.rs). */
export interface NewTabView {
  wallpaper: WallpaperId
  showSites: boolean
}

export const DEFAULT_VIEW: Readonly<NewTabView> = { wallpaper: 'aurora', showSites: true }

export interface StoredSettings {
  sites: Site[]
  /** Вид, который страница до 1.5 хранила сама. null — не хранила. */
  view: NewTabView | null
}

export const STORAGE_KEY = 'encrypt.newtab.v1'

const WALLPAPER_IDS = new Set<string>(['none', 'aurora', 'dusk', 'mist', 'custom'])

/** Вид из адреса страницы: `?wallpaper=dusk&sites=0`. null — ядро его не знает. */
export function viewFromQuery(search: string): NewTabView | null {
  const params = new URLSearchParams(search)
  const wallpaper = params.get('wallpaper') ?? ''
  const sites = params.get('sites')
  if (!WALLPAPER_IDS.has(wallpaper) || (sites !== '0' && sites !== '1')) return null
  return { wallpaper: wallpaper as WallpaperId, showSites: sites === '1' }
}

/** Тот же адрес с видом: так страница один раз сообщает ядру прежний выбор. */
export function withView(search: string, view: NewTabView): string {
  const params = `wallpaper=${view.wallpaper}&sites=${view.showSites ? 1 : 0}`
  return search.length > 1 ? `${search}&${params}` : `?${params}`
}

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

/** Разбирает сохранённое; всё неизвестное или повреждённое — по умолчанию. */
export function parseSettings(raw: string | null): StoredSettings {
  const base: StoredSettings = { sites: DEFAULT_SITES.map((s) => ({ ...s })), view: null }
  if (!raw) return base
  let data: unknown
  try {
    data = JSON.parse(raw)
  } catch {
    return base
  }
  if (!data || typeof data !== 'object') return base
  const d = data as Record<string, unknown>
  const wallpaper = typeof d.wallpaper === 'string' && WALLPAPER_IDS.has(d.wallpaper) ? (d.wallpaper as WallpaperId) : null
  const showSites = typeof d.showSites === 'boolean' ? d.showSites : null
  return {
    sites: Array.isArray(d.sites) ? d.sites.filter(validSite).slice(0, MAX_SITES) : base.sites,
    view:
      wallpaper === null && showSites === null
        ? null
        : { wallpaper: wallpaper ?? DEFAULT_VIEW.wallpaper, showSites: showSites ?? DEFAULT_VIEW.showSites },
  }
}

export function loadSettings(storage: Pick<Storage, 'getItem'> = localStorage): StoredSettings {
  try {
    return parseSettings(storage.getItem(STORAGE_KEY))
  } catch {
    return parseSettings(null) // localStorage недоступен
  }
}

export function saveSites(sites: Site[], storage: Pick<Storage, 'setItem'> = localStorage) {
  try {
    storage.setItem(STORAGE_KEY, JSON.stringify({ sites }))
  } catch {
    /* переполнение или запрет — набор просто не сохранится */
  }
}
