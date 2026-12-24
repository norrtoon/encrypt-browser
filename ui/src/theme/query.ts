/**
 * Тема из адреса страницы. Ядро открывает интерфейс, новую вкладку и настройки с
 * параметрами темы (`ThemeSettings::query`, crates/core/src/theme.rs), чтобы первый кадр
 * сразу был в нужных цветах: `?mode=dark&palette=blue&accent=%2322c55e&tint=0`.
 */
import { isHex } from './color'
import { PALETTES, type PaletteId } from './palette'
import type { ThemeSettings } from './theme'

/** Неизвестные и неподходящие значения пропускаются. */
export function themeFromQuery(search: string): Partial<ThemeSettings> {
  const params = new URLSearchParams(search)
  const out: Partial<ThemeSettings> = {}
  const mode = params.get('mode')
  if (mode === 'dark' || mode === 'light' || mode === 'system') out.mode = mode
  const palette = params.get('palette')
  if (PALETTES.some((p) => p.id === palette)) out.palette = palette as PaletteId
  const accent = params.get('accent')
  if (accent && isHex(accent)) out.customAccent = accent.startsWith('#') ? accent : `#${accent}`
  if (params.get('tint') === '0') out.siteTint = false
  if (params.get('private') === '1') out.privateWindow = true
  if (params.get('power') === 'saving') out.powerSaving = true
  return out
}
