/**
 * Разделы и настройки: порядок, названия, слова для поиска. Новый раздел — запись здесь и
 * блок в SettingsPage.svelte. Настройка с `needs` видна, только если браузер её умеет;
 * раздел без видимых настроек исчезает сам.
 */
import type { Features } from './types'

export type SectionId = 'search' | 'appearance' | 'tabs' | 'newtab' | 'sites'
export type ItemId =
  | 'engine'
  | 'networkSuggestions'
  | 'customEngines'
  | 'mode'
  | 'palette'
  | 'siteTint'
  | 'transparency'
  | 'tabLayout'
  | 'wallpaper'
  | 'showSites'
  | 'permissions'
  | 'reset'

export interface Item {
  id: ItemId
  title: string
  /** Другие слова, по которым эту настройку ищут. */
  keywords: string
  needs?: keyof Features
}

export interface Section {
  id: SectionId
  title: string
  items: Item[]
}

const SECTIONS: readonly Section[] = [
  {
    id: 'search',
    title: 'Поиск',
    items: [
      { id: 'engine', title: 'Поисковик по умолчанию', keywords: 'поисковая система google яндекс duckduckgo bing brave startpage адресная строка' },
      { id: 'networkSuggestions', title: 'Подсказки поисковика', keywords: 'адресная строка сетевые запросы' },
      { id: 'customEngines', title: 'Свои поисковики', keywords: 'добавить поисковую систему шаблон адрес %s' },
    ],
  },
  {
    id: 'appearance',
    title: 'Внешний вид',
    items: [
      { id: 'mode', title: 'Режим', keywords: 'тема темная светлая системная как в системе ночь оформление' },
      { id: 'palette', title: 'Цвет', keywords: 'палитра акцент тема фиолетовая изумрудная синяя янтарная розовая свой оформление' },
      { id: 'siteTint', title: 'Окраска под сайт', keywords: 'цвет панели сайта тема' },
      { id: 'transparency', title: 'Прозрачность', keywords: 'стекло полупрозрачность размытие панели', needs: 'transparency' },
      // Касается всех разделов, отдельного раздела ради одной кнопки нет.
      { id: 'reset', title: 'Вернуть настройки по умолчанию', keywords: 'сброс сбросить все настроек начальные восстановить' },
    ],
  },
  {
    id: 'tabs',
    title: 'Вкладки',
    items: [
      { id: 'tabLayout', title: 'Расположение вкладок', keywords: 'вид горизонтальные вертикальные боковая панель сбоку сверху', needs: 'verticalTabs' },
    ],
  },
  {
    id: 'newtab',
    title: 'Новая вкладка',
    items: [
      { id: 'wallpaper', title: 'Обои', keywords: 'фон картинка сияние сумерки дымка стартовая страница' },
      { id: 'showSites', title: 'Частые сайты', keywords: 'плитки закладки быстрый доступ стартовая страница' },
    ],
  },
  {
    id: 'sites',
    title: 'Сайты',
    items: [
      { id: 'permissions', title: 'Разрешения сайтов', keywords: 'камера микрофон геопозиция геолокация уведомления доступ запретить', needs: 'sitePermissions' },
    ],
  },
]

/** Разделы, которые есть что показать. */
export function availableSections(features: Features): Section[] {
  return SECTIONS.map((s) => ({ ...s, items: s.items.filter((i) => !i.needs || features[i.needs]) })).filter(
    (s) => s.items.length > 0,
  )
}

const words = (text: string) => text.toLowerCase().replaceAll('ё', 'е').split(/\s+/).filter(Boolean)

/**
 * Поиск: каждое слово запроса должно начинать какое-то слово названия, раздела или ключевых слов.
 * Пустой запрос возвращает всё.
 */
export function searchSections(sections: readonly Section[], query: string): Section[] {
  const wanted = words(query)
  if (!wanted.length) return [...sections]
  return sections
    .map((s) => ({
      ...s,
      items: s.items.filter((i) => {
        const known = words(`${s.title} ${i.title} ${i.keywords}`)
        return wanted.every((w) => known.some((k) => k.startsWith(w)))
      }),
    }))
    .filter((s) => s.items.length > 0)
}
