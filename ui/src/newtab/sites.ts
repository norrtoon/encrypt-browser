/**
 * Частые сайты. Пока это набор по умолчанию, который пользователь правит;
 * настоящие «частые» из истории появятся на этапе 2.
 * Цвет плитки — данные сайта (как theme-color), а не цвет темы.
 */
import { contrast, oklchToRgb, parseHex, toHex } from '../theme/color'

export interface Site {
  id: string
  title: string
  url: string
  /** Цвет плитки; null — рассчитать из домена. */
  color: string | null
}

export const MAX_SITES = 8

export const DEFAULT_SITES: readonly Site[] = [
  { id: 'youtube', title: 'YouTube', url: 'https://www.youtube.com/', color: '#ff0033' },
  { id: 'wikipedia', title: 'Википедия', url: 'https://ru.wikipedia.org/', color: '#54595d' },
  { id: 'github', title: 'GitHub', url: 'https://github.com/', color: '#24292f' },
  { id: 'gmail', title: 'Gmail', url: 'https://mail.google.com/', color: '#ea4335' },
  { id: 'telegram', title: 'Telegram', url: 'https://web.telegram.org/', color: '#229ed9' },
  { id: 'habr', title: 'Хабр', url: 'https://habr.com/', color: '#65a3be' },
  { id: 'reddit', title: 'Reddit', url: 'https://www.reddit.com/', color: '#ff4500' },
  { id: 'maps', title: 'Карты', url: 'https://www.google.com/maps', color: '#34a853' },
]

export function hostOf(url: string): string {
  try {
    return new URL(url).host.replace(/^www\./, '')
  } catch {
    return url
  }
}

/** Название по умолчанию для нового сайта: домен без www и TLD, с заглавной. */
export function titleFromUrl(url: string): string {
  const host = hostOf(url)
  const parts = host.split('.')
  const name = parts.length > 1 ? parts[parts.length - 2] : parts[0]
  return name ? name.charAt(0).toUpperCase() + name.slice(1) : host
}

export function letterOf(site: Pick<Site, 'title' | 'url'>): string {
  const source = site.title.trim() || hostOf(site.url)
  return (source.match(/[\p{L}\p{N}]/u)?.[0] ?? '?').toUpperCase()
}

/** Цвет плитки из домена: устойчивый тон, средняя светлота. */
export function colorFromHost(host: string): string {
  let h = 0
  for (const ch of host) h = (h * 31 + ch.codePointAt(0)!) >>> 0
  return toHex(oklchToRgb({ l: 0.58, c: 0.13, h: h % 360 }))
}

export function tileColor(site: Site): string {
  return site.color ?? colorFromHost(hostOf(site.url))
}

/** Буква на плитке — светлая или тёмная, что контрастнее. */
export function inkOn(color: string): string {
  const bg = parseHex(color)
  const light = '#ffffff'
  const dark = '#121214'
  return contrast(bg, parseHex(light)) >= contrast(bg, parseHex(dark)) ? light : dark
}

let counter = 0
export const newSiteId = () => `s${Date.now().toString(36)}${(++counter).toString(36)}`
