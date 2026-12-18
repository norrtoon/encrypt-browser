/**
 * Модель вкладок для интерфейса браузера. Сейчас её заполняет фиктивный движок
 * превью; на этапе 1 те же данные будут приходить событиями ядра по IPC
 * (TabUpdated, LoadProgress …), а действия компонентов станут командами
 * (OpenTab, CloseTab, ActivateTab, MoveTab …).
 */

export type TabLayout = 'horizontal' | 'vertical'

export interface TabData {
  id: string
  title: string
  /** Пустая строка — новая вкладка без адреса. */
  url: string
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
}

export interface TabGroup {
  id: string
  title: string
  collapsed: boolean
}

/** Действия интерфейса вкладок. На этапе 1 каждое станет командой ядра по IPC. */
export interface ChromeActions {
  onselect: (id: string) => void
  onclose: (id: string) => void
  onadd: () => void
  onreorder: (ids: string[]) => void
  onmove: (id: string, delta: -1 | 1) => void
  ontogglemute: (id: string) => void
  ontogglegroup: (id: string) => void
  ontogglesidebar: () => void
  onback: () => void
  onforward: () => void
  onreload: () => void
  onstop: () => void
  onnavigate: (input: string) => void
  onbookmark: () => void
  onblocker: () => void
  onai: () => void
  onmenu: () => void
  onstopai: () => void
}
