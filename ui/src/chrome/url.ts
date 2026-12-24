/** Разбор адреса для показа в адресной строке и вкладке. */
import { plainText } from '../text'
import type { IconName } from './icons'

export interface UrlParts {
  /** Соединение защищено (https). */
  secure: boolean
  /** Домен без www — выделяется в адресной строке. */
  host: string
  /** Путь, запрос и якорь — приглушены. Пусто для корня. */
  rest: string
}

export function urlParts(url: string): UrlParts | null {
  let u: URL
  try {
    u = new URL(url)
  } catch {
    return null
  }
  if (u.protocol !== 'http:' && u.protocol !== 'https:') {
    return { secure: false, host: url, rest: '' }
  }
  const host = u.host.replace(/^www\./, '')
  const path = u.pathname === '/' ? '' : u.pathname
  return { secure: u.protocol === 'https:', host, rest: path + u.search + u.hash }
}

/** Страница самого браузера: своё имя и значок вместо адреса и замка. */
export interface InternalPage {
  name: string
  icon: IconName
}

const INTERNAL_PAGES: Readonly<Record<string, InternalPage>> = {
  'encrypt://settings': { name: 'Настройки', icon: 'gear' },
  'encrypt://history': { name: 'История', icon: 'history' },
  'encrypt://bookmarks': { name: 'Закладки', icon: 'star' },
  'encrypt://downloads': { name: 'Загрузки', icon: 'download' },
}

/** Адрес служебной страницы ядро присылает без параметров, поэтому сравниваем целиком. */
export function internalPage(url: string): InternalPage | null {
  return Object.hasOwn(INTERNAL_PAGES, url) ? INTERNAL_PAGES[url] : null
}

/** Короткое имя для вкладки без заголовка: домен или «Новая вкладка». */
export function displayTitle(title: string, url: string): string {
  const plain = plainText(title)
  if (plain.trim()) return plain
  return internalPage(url)?.name ?? (urlParts(url)?.host || 'Новая вкладка')
}

const SCHEME_RE = /^[a-z][a-z\d+.-]*:/i
const HOST_LIKE_RE = /^(localhost|[\w-]+(\.[\w-]+)+)(:\d+)?(\/.*)?$/i

/**
 * Превращает ввод в адресной строке в URL: адрес как есть, домен — с https://,
 * остальное — поисковый запрос к searchUrl (подставляется вместо %s).
 */
export function inputToUrl(input: string, searchUrl: string): string | null {
  const text = input.trim()
  if (!text) return null
  if (/\s/.test(text)) return searchUrl.replace('%s', encodeURIComponent(text))
  // Домен проверяем первым: «localhost:5173» — это адрес, а не схема «localhost:».
  if (HOST_LIKE_RE.test(text)) return new URL(`https://${text}`).href
  if (SCHEME_RE.test(text)) {
    try {
      return new URL(text).href
    } catch {
      /* не адрес — ищем */
    }
  }
  return searchUrl.replace('%s', encodeURIComponent(text))
}
