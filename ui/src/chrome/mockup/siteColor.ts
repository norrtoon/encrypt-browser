/**
 * Цвета, производные от цвета сайта (данные страницы, не тема): чем писать
 * поверх плашки цвета сайта — светлым или тёмным, что контрастнее.
 */
import { contrast, isHex, parseHex } from '../../theme/color'

const LIGHT = '#ffffff'
const DARK = '#121214'

export function inkOn(siteColor: string | null): string | null {
  if (!siteColor || !isHex(siteColor)) return null
  const bg = parseHex(siteColor)
  return contrast(bg, parseHex(LIGHT)) >= contrast(bg, parseHex(DARK)) ? LIGHT : DARK
}
