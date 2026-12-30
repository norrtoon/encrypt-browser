/**
 * Данные и действия интерфейса вкладок. В приложении данные приходят событиями ядра, а
 * действия становятся командами IPC (tabs.svelte.ts); в превью их заменяет фиктивный
 * движок (preview/).
 */

import type { Snippet } from 'svelte'

export type TabLayout = 'horizontal' | 'vertical'

export interface TabData {
  id: string
  title: string
  /** Пустая строка — новая вкладка без адреса. */
  url: string
  /** Адрес иконки сайта; null — запасной значок. */
  favicon: string | null
  /**
   * Цвет сайта (meta theme-color или вычисленный ядром), для окраски панели и
   * запасной иконки. Это данные страницы, а не цвет темы; null — сайт цвета не дал.
   */
  siteColor: string | null
  pinned: boolean
  groupId: string | null
  loading: boolean
  audible: boolean
  muted: boolean
  /** Вкладкой управляет ИИ-агент: рамка и значок цвета --ai. */
  aiControlled: boolean
  canGoBack: boolean
  canGoForward: boolean
  /** Сколько запросов заблокировано на странице. */
  blocked: number
  bookmarked: boolean
  pane?: 1 | 2
  /** Сайт сейчас видит через камеру или слышит через микрофон. */
  capturing?: boolean
}

export interface TabGroup {
  id: string
  title: string
  collapsed: boolean
}

/** Чего в панели навигации может не быть: запрос разрешения, знак камеры, кнопка загрузок. */
export interface NavSlots {
  prepareBookmark?: () => void
  navigatePane?: (id: string, url: string) => void
  comparePages?: Snippet
  swapPanes?: Snippet
  /** На месте адреса, пока сайт ждёт ответа. */
  prompt?: Snippet
  /** Внутри адресной строки, перед её кнопками. */
  marks?: Snippet<[string]>
  /** Между адресом и кнопками справа: поиск по странице. Адрес остаётся виден. */
  find?: Snippet
  /** Справа от адресной строки. */
  tools?: Snippet
}

/**
 * Действия интерфейса вкладок. Необязательные — то, чего в браузере ещё нет: без
 * обработчика компонент не показывает и кнопку.
 */
export interface ChromeActions {
  /** `keepFocus` — выбор стрелками: фокус остаётся в полосе вкладок. */
  onselect: (id: string, options?: { keepFocus?: boolean }) => void
  onclose: (id: string) => void
  onadd: () => void
  onreorder: (ids: string[]) => void
  /** Вкладку вытащили из полосы и отпустили в точке окна (может быть за его краем). */
  ondragout?: (id: string, x: number, y: number) => void
  /** Место вкладки, перенесённой из другого окна. */
  onplace?: (id: string, index: number) => void
  onmove: (id: string, delta: -1 | 1) => void
  ontogglemute: (id: string) => void
  /** Контекстное меню вкладки в точке окна. */
  ontabmenu?: (id: string, x: number, y: number) => void
  ontogglegroup?: (id: string) => void
  ontogglesidebar?: () => void
  onback: () => void
  onforward: () => void
  onreload: () => void
  onstop: () => void
  onnavigate: (input: string) => void
  onbookmark?: (tabId?: string) => void
  onblocker?: () => void
  onai?: () => void
  onmenu?: () => void
  onstopai?: () => void
}
