/**
 * IPC интерфейса с Rust-ядром (SPEC §3). Типы повторяют crate `ipc`
 * (crates/ipc/src/lib.rs): при изменении меняйте оба места.
 *
 * - UI → ядро: `send(command)` → `window.encryptIpc.send(json)`. Мост ставит renderer
 *   только в страницу `encrypt://ui/…`; у страниц сайтов его нет.
 * - ядро → UI: ядро вызывает `window.__encryptReceive(event)` в служебной вьюшке.
 *
 * Механизм и проверки безопасности описаны в docs/ipc.md.
 */
import type { Suggestion } from '../suggest/suggest'
import type { ThemeSettings } from '../theme/theme'

/** Вкладка, как её присылает ядро (`encrypt_core::tabs::Tab`). */
export interface TabInfo {
  id: number
  /** Адрес; на странице новой вкладки пустой. */
  url: string
  title: string
  favicon: string | null
  /** Цвет сайта `#rrggbb`: `<meta name="theme-color">`, иначе цвет значка сайта. */
  siteColor: string | null
  loading: boolean
  canGoBack: boolean
  canGoForward: boolean
  pinned: boolean
  audible: boolean
  muted: boolean
}

/** Навигационные команды относятся к активной вкладке. */
import type { PermissionRequest, PermissionDecision } from '../permissions/types'

export type Command =
  | { type: 'PermissionDecision'; id: string; decision: PermissionDecision }
  | { type: 'ShowPermissions' }
  | import('../downloads/types').DownloadCommand
  | { type: 'Star' }
  | { type: 'NavigatePane'; id: number; url: string }
  | { type: 'PairTabs'; id?: number }
  | { type: 'UnpairTabs' | 'SwapPanes' }
  | { type: 'CompareTabs'; request: number }
  | { type: 'FocusPopup' }
  | { type: 'EditBarBookmark'; edit: import('../library/types').BookmarkEdit }
  | { type: 'EditBookmark'; edit: import('../library/types').BookmarkEdit }
  | { type: 'Back' }
  | { type: 'Forward' }
  | { type: 'Reload' }
  | { type: 'Stop' }
  /** `url` — адрес или поисковый запрос из адресной строки. */
  | { type: 'Navigate'; url: string }
  | { type: 'NewTab'; url?: string }
  /** Новое окно (Cmd+N) и последняя закрытая вкладка или окно (Cmd+Shift+T). */
  | { type: 'NewWindow' }
  | { type: 'ReopenClosed' }
  | { type: 'CloseTab'; id: number }
  /** `keepFocus` — не переводить фокус на страницу (выбор стрелками в полосе). */
  | { type: 'ActivateTab'; id: number; keepFocus?: boolean }
  | { type: 'MoveTab'; id: number; index: number }
  /** Вкладку вытащили из полосы и отпустили в точке интерфейса (может быть за его краем). */
  | { type: 'DropTab'; id: number; x: number; y: number }
  | { type: 'SetTabMuted'; id: number; muted: boolean }
  /** Меню вкладки в точке интерфейса (пункты показывает и выполняет ядро). */
  | { type: 'ShowTabMenu'; id: number; x: number; y: number }
  /** Фокус пришёл в адресную строку или ушёл из неё: пока он там, нужны подсказки. */
  | { type: 'EditAddress'; editing: boolean }
  | { type: 'Suggest'; request: number; text: string }
  /** Подсказка номер `index` из списка `batch` (событие `Suggestions`). */
  | { type: 'OpenSuggestion'; batch: number; index: number; newTab: boolean }
  /** Окошко поверх страницы (popup.ts), место — в координатах интерфейса. */
  | { type: 'ShowPopup'; x: number; y: number; width: number; height: number }
  | { type: 'HidePopup' }

export type IpcEvent =
  | { type: 'Permissions'; request: PermissionRequest | null; captures: { tab: number; camera: boolean; microphone: boolean }[] }
  | { type: 'ComparisonText'; request: number; id: number; text: string }
  | import('../downloads/types').DownloadsEvent
  | { type: 'Bookmarks'; items: Omit<import('../library/types').Bookmark, 'favicon'>[] }
  | { type: 'BookmarkEditor'; id: string; added: boolean }
  | { type: 'BookmarkFailed' }
  | {
      /** Окно вошло в полноэкранный режим или вышло из него. `content` — режим
       *  запросила страница (видео, Fullscreen API). */
      type: 'FullscreenChanged'
      fullscreen: boolean
      content: boolean
    }
  | {
      /** Полный список вкладок по порядку и активная вкладка. */
      type: 'TabsChanged'
      tabs: TabInfo[]
      active: number | null
      pair?: [number, number]
    }
  | { type: 'TabUpdated'; tab: TabInfo }
  /** Вкладку перенесли из другого окна и отпустили в точке `x`: её место выбирает полоса. */
  | { type: 'TabDropped'; id: number; x: number }
  /** Поставить фокус в адресную строку (новая вкладка, Cmd+L). `select` — выделить
   *  текст, даже если фокус уже там. */
  | { type: 'FocusAddressBar'; select: boolean }
  /** Введённый адрес не поддерживается: перехода не было, ввод остаётся в поле. */
  | { type: 'AddressUnsupported' }
  /** Тему сменили в настройках. */
  | { type: 'ThemeChanged'; theme: Pick<ThemeSettings, 'mode' | 'palette' | 'customAccent' | 'siteTint'> }
  /** Подсказки к запросу `request`. Приходят ещё раз, если за это время удалили историю. */
  | { type: 'Suggestions'; request: number; batch: number; items: Omit<Suggestion, 'id'>[] }
  /** Ядро спрятало окошко: окно подвинули, сменили его размер или режим. */
  | { type: 'PopupHidden' }

interface Bridge {
  send(json: string): void
}

declare global {
  interface Window {
    encryptIpc?: Bridge
    __encryptReceive?: (event: IpcEvent) => void
  }
}

type Listener = (event: IpcEvent) => void
const listeners = new Set<Listener>()

/** `true`, если страница открыта в Encrypt и мост к ядру доступен. */
export function isConnected(): boolean {
  return typeof window.encryptIpc?.send === 'function'
}

/** Отправляет команду ядру. Вне Encrypt (обычный браузер, `npm run dev`) ничего не делает. */
export function send(command: Command): void {
  window.encryptIpc?.send(JSON.stringify(command))
}

/** Подписка на события ядра. Возвращает функцию отписки. */
export function onEvent(listener: Listener): () => void {
  listeners.add(listener)
  return () => listeners.delete(listener)
}

window.__encryptReceive = (event: IpcEvent) => {
  for (const listener of listeners) listener(event)
}
