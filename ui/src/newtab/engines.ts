/**
 * Поисковики страницы новой вкладки. Список и шаблоны — как в crate `search`
 * (crates/search/src/engines.rs). Выбранный в браузере поисковик ядро передаёт параметрами
 * адреса страницы (`engineFromQuery`): моста у страницы нет.
 *
 * Цвет и буква — данные для значка поисковика (как цвет сайта), а не цвета темы.
 * Логотипы не грузим: страница не делает сетевых запросов при открытии.
 */
import { resolveInput } from './input'

export type EngineId = 'google' | 'duckduckgo' | 'bing' | 'yandex' | 'brave' | 'startpage'

export interface SearchEngine {
  /** `custom` — свой поисковик из настроек браузера. */
  id: EngineId | 'custom'
  name: string
  /** Шаблон адреса поиска, %s заменяется закодированным запросом. */
  template: string
  letter: string
  color: string
}

export const ENGINES: readonly SearchEngine[] = [
  { id: 'google', name: 'Google', template: 'https://www.google.com/search?q=%s', letter: 'G', color: '#4285f4' },
  { id: 'duckduckgo', name: 'DuckDuckGo', template: 'https://duckduckgo.com/?q=%s', letter: 'D', color: '#de5833' },
  { id: 'bing', name: 'Bing', template: 'https://www.bing.com/search?q=%s', letter: 'B', color: '#0c8484' },
  { id: 'yandex', name: 'Яндекс', template: 'https://yandex.ru/search/?text=%s', letter: 'Я', color: '#fc3f1d' },
  { id: 'brave', name: 'Brave Search', template: 'https://search.brave.com/search?q=%s', letter: 'B', color: '#fb542b' },
  { id: 'startpage', name: 'Startpage', template: 'https://www.startpage.com/sp/search?query=%s', letter: 'S', color: '#6573ff' },
]

export const DEFAULT_ENGINE: EngineId = 'google'

export function engineById(id: string): SearchEngine {
  return ENGINES.find((e) => e.id === id) ?? ENGINES.find((e) => e.id === DEFAULT_ENGINE)!
}

/** Свой поисковик: те же правила, что у `validate_template` в crate `search`. */
function customEngine(name: string, template: string): SearchEngine | null {
  const authority = /^https?:\/\/([^/\\?#]+)/i.exec(template)?.[1]
  if (!name.trim() || !authority || authority.includes('%s')) return null
  if (/[\s\p{Cc}]/u.test(template) || template.split('%s').length !== 2) return null
  let url: URL
  try {
    url = new URL(template.replace('%s', 'query'))
  } catch {
    return null
  }
  const loopback = url.hostname === 'localhost' || url.hostname === '[::1]' || /^127(\.\d+){3}$/.test(url.hostname)
  if (url.username || url.password || (url.protocol !== 'https:' && !loopback)) return null
  return { id: 'custom', name: name.trim(), template, letter: [...name.trim()][0].toUpperCase(), color: '#6b6b76' }
}

/**
 * Поисковик, выбранный в браузере: `?engine=yandex` или
 * `?engine=custom&name=…&template=…`. Неизвестный или неподходящий — по умолчанию.
 */
export function engineFromQuery(search: string): SearchEngine {
  const params = new URLSearchParams(search)
  const id = params.get('engine') ?? ''
  const custom =
    id === 'custom' ? customEngine(params.get('name') ?? '', params.get('template') ?? '') : null
  return custom ?? engineById(id)
}

/** Поисковики для переключателя: встроенные и свой, если в браузере выбран он. */
export function engineChoices(browserEngine: SearchEngine): readonly SearchEngine[] {
  return browserEngine.id === 'custom' ? [...ENGINES, browserEngine] : ENGINES
}

export function searchUrl(engine: SearchEngine, query: string): string {
  // Функция, а не строка: в строке замены `$&` и подобное имеют особый смысл.
  return engine.template.replace('%s', () => encodeURIComponent(query.trim()))
}

export type Destination = { kind: 'open'; url: string } | { kind: 'unsupported' }

/**
 * Куда перейти по тексту из поля: адрес как есть или поиск выбранным поисковиком.
 * `null` — поле пустое.
 */
export function destination(input: string, engine: SearchEngine): Destination | null {
  const resolved = resolveInput(input)
  if (!resolved || resolved.kind === 'unsupported') return resolved
  return { kind: 'open', url: resolved.kind === 'url' ? resolved.url : searchUrl(engine, resolved.query) }
}
