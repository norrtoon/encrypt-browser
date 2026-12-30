/**
 * Данные и действия экрана настроек. Хранит и применяет настройки владелец (ядро):
 * экран показывает `values` и сообщает об изменениях, своего хранилища у него нет.
 */
import type { PermissionKind, PermissionValue } from '../permissions/types'
import { DEFAULT_THEME, type ThemeSettings } from '../theme/theme'

/** Поисковик в списке. У своих `id` выдаёт ядро. */
export interface EngineOption {
  id: string
  name: string
  template: string
}

export type TabLayout = 'horizontal' | 'vertical'
export type WallpaperId = 'none' | 'aurora' | 'dusk' | 'mist' | 'custom'

export interface SettingsValues
  extends Pick<ThemeSettings, 'mode' | 'palette' | 'customAccent' | 'siteTint' | 'transparency'> {
  /** id встроенного или своего поисковика. */
  engine: string
  networkSuggestions: boolean
  customEngines: EngineOption[]
  tabLayout: TabLayout
  wallpaper: WallpaperId
  showSites: boolean
}

/** Что уже умеет браузер. Настройка без флага не показывается и не ищется. */
export interface Features {
  verticalTabs: boolean
  transparency: boolean
  /** Своя картинка на новой вкладке. */
  customWallpaper: boolean
  /** Запросы камеры, микрофона, геопозиции и уведомлений. */
  sitePermissions: boolean
}

export interface EngineDraft {
  /** null — новый поисковик. */
  id: string | null
  name: string
  template: string
}

export interface SettingsActions {
  onchange: (patch: Partial<Omit<SettingsValues, 'customEngines'>>) => void
  /** Показать, но не сохранять: пока пользователь ведёт мышью по выбору цвета. */
  onpreview: (patch: Pick<SettingsValues, 'customAccent'>) => void
  /** Ответ ядра: null — сохранено, иначе текст ошибки для пользователя. */
  onsaveengine: (draft: EngineDraft) => Promise<string | null>
  ondeleteengine: (id: string) => void
  onpickwallpaper: (file: File) => void
  onreset: () => void
  onpermission?: (host: string, kind: PermissionKind, value: PermissionValue) => void
  onforgetsite?: (host: string) => void
}

export const DEFAULTS: Readonly<Omit<SettingsValues, 'customEngines'>> = {
  engine: 'google',
  networkSuggestions: false,
  mode: DEFAULT_THEME.mode,
  palette: DEFAULT_THEME.palette,
  customAccent: DEFAULT_THEME.customAccent,
  siteTint: DEFAULT_THEME.siteTint,
  transparency: DEFAULT_THEME.transparency,
  tabLayout: 'horizontal',
  wallpaper: 'aurora',
  showSites: true,
}

export function isDefault(values: SettingsValues): boolean {
  return (Object.keys(DEFAULTS) as (keyof typeof DEFAULTS)[]).every((key) => values[key] === DEFAULTS[key])
}
