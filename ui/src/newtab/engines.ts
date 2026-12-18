/**
 * Поисковики страницы новой вкладки. Пока список живёт здесь; позже его
 * источником станут crate `search` и настройки браузера.
 *
 * Цвет и буква — данные для значка поисковика (как цвет сайта), а не цвета темы.
 * Логотипы не грузим: страница не делает сетевых запросов при открытии.
 */
import { resolveInput } from './input'

export type EngineId = 'google' | 'duckduckgo' | 'bing' | 'yandex' | 'brave' | 'startpage'

export interface SearchEngine {
  id: EngineId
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

export function searchUrl(engine: SearchEngine, query: string): string {
  return engine.template.replace('%s', encodeURIComponent(query.trim()))
}

/** Куда перейти по тексту из поля: адрес как есть или поиск выбранным поисковиком. */
export function destination(input: string, engine: SearchEngine): string | null {
  const resolved = resolveInput(input)
  if (!resolved) return null
  return resolved.kind === 'url' ? resolved.url : searchUrl(engine, resolved.query)
}
