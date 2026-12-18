/**
 * Фиктивные сайты для превью. Цвета здесь — данные страниц (как meta theme-color),
 * а не цвета темы: в приложении их будет присылать ядро.
 */
export interface MockSite {
  host: string
  title: string
  color: string | null
  blocked: number
}

export const SITES: readonly MockSite[] = [
  { host: 'aurora-travel.com', title: 'Aurora — путешествия на север', color: '#0f766e', blocked: 14 },
  { host: 'ember.studio', title: 'Ember Studio — портфолио', color: '#c2410c', blocked: 3 },
  { host: 'docs.lumen.dev', title: 'Lumen Docs — Быстрый старт', color: '#1d4ed8', blocked: 0 },
  { host: 'mail.example.com', title: 'Входящие (3) — Почта', color: '#be123c', blocked: 2 },
  { host: 'calendar.example.com', title: 'Календарь — декабрь', color: '#4338ca', blocked: 0 },
  { host: 'tracker.lumen.dev', title: 'Задачи спринта — Tracker', color: '#7c3aed', blocked: 0 },
  { host: 'notes.example.org', title: 'Заметки: план релиза', color: null, blocked: 0 },
  { host: 'kitchen-stories.ru', title: 'Рецепт: пирог с брусникой и очень длинным названием', color: '#a16207', blocked: 37 },
  { host: 'radio.example.net', title: 'Ночное радио — эфир', color: '#18181b', blocked: 6 },
  { host: 'maps.example.com', title: 'Карты — маршрут', color: '#15803d', blocked: 1 },
  { host: 'forum.example.org', title: 'Форум: как выбрать браузер', color: null, blocked: 128 },
  { host: 'shop.example.com', title: 'Корзина — Магазин', color: '#db2777', blocked: 22 },
]

export const SEARCH_URL = 'https://search.example.com/?q=%s'

export function siteFor(url: string): MockSite | null {
  try {
    const host = new URL(url).host.replace(/^www\./, '')
    return SITES.find((s) => s.host === host) ?? null
  } catch {
    return null
  }
}

export const site = (host: string) => SITES.find((s) => s.host === host)!
