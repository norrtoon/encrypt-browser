/**
 * Мост страницы истории к ядру. Типы повторяют crates/ipc/src/history.rs: при изменении
 * меняйте оба места.
 *
 * Мост есть только у страниц `encrypt://history` и `encrypt://bookmarks` (docs/ipc.md): настройками и чужими
 * вкладками отсюда не управлять.
 */
import { dayStart } from '../text'
import type { ThemeSettings } from '../theme/theme'
import type { Bookmark, BookmarkEdit, LibrarySection, HistoryActions, HistoryData, HistoryEntry, TimeRange } from './types'

/** Место в списке, с которого ядро продолжит. */
export interface Place {
  at: number
  id: number
}

export type HistoryCommand =
  | import('../downloads/types').DownloadCommand
  | { type: 'ListBookmarks' }
  | { type: 'Library'; section: LibrarySection }
  | { type: 'OpenDownloadsFolder' }
  | { type: 'EditBookmark'; edit: BookmarkEdit }
  | { type: 'Find'; request: number; text: string; after: Place | null }
  | { type: 'Count'; request: number; range: TimeRange }
  | { type: 'Remove'; id: number }
  | { type: 'RemoveSite'; site: string }
  | { type: 'RemoveRange'; range: TimeRange }
  | { type: 'Open'; url: string; newTab: boolean }

export type Removed = { kind: 'row'; url: string; at: number } | { kind: 'site'; site: string } | { kind: 'range' }

export type HistoryEvent =
  | import('../downloads/types').DownloadsEvent
  | { type: 'Bookmarks'; items: Omit<Bookmark, 'favicon'>[] }
  | { type: 'BookmarkFailed' }
  | { type: 'FolderFailed' }
  | { type: 'Theme'; theme: Pick<ThemeSettings, 'mode' | 'palette' | 'customAccent' | 'siteTint'> }
  | {
      type: 'Found'
      request: number
      entries: { id: number; url: string; title: string; site: string; at: number }[]
      next: Place | null
    }
  | { type: 'Counted'; request: number; count: number }
  /** Удалить не вышло, записи остались. */
  | { type: 'NotRemoved' }
  | { type: 'Removed'; what: Removed }

declare global {
  interface Window {
    encryptHistory?: { send(json: string): void }
    __encryptHistory?: (event: HistoryEvent) => void
  }
}

/**
 * Действия страницы → команды ядра. `receive` передаёт сюда события ядра, `show` получает
 * список, когда он меняется.
 */
export function createBridge(send: (command: HistoryCommand) => void, show: (data: HistoryData) => void) {
  let entries: HistoryEntry[] = []
  let next: Place | null = null
  /** Что сейчас ищут. */
  let text = ''
  /** Запрос без ответа. Он один: пока ядро ищет, набирают дальше, и нужен только последний. */
  let asked: { request: number; append: boolean } | null = null
  /** Список надо запросить заново, когда придёт ответ на `asked`. */
  let stale = false
  const counting = new Map<number, (count: number) => void>()
  let request = 0
  let failed = false

  function ask(after: Place | null) {
    asked = { request: ++request, append: after !== null }
    send({ type: 'Find', request, text, after })
  }

  /** Список с начала. */
  function reload() {
    if (asked) stale = true
    else ask(null)
  }

  const publish = () => show({ entries, more: next !== null, failed })

  const actions: HistoryActions = {
    onopen: (url, { newTab }) => send({ type: 'Open', url, newTab }),
    onsearch: (query) => {
      text = query
      reload()
    },
    onmore: () => {
      // Если ответа ещё ждут, список попросит снова, когда получит его.
      if (!asked && next) ask(next)
    },
    onremove: (id) => send({ type: 'Remove', id: Number(id) }),
    onremovesite: (site) => send({ type: 'RemoveSite', site }),
    onremoverange: (range) => send({ type: 'RemoveRange', range }),
    oncount: (range) =>
      new Promise((resolve) => {
        counting.set(++request, resolve)
        send({ type: 'Count', request, range })
      }),
  }

  function receive(event: HistoryEvent) {
    if (event.type === 'Found') {
      if (event.request !== asked?.request) return
      const { append } = asked
      asked = null
      if (stale) {
        stale = false
        return ask(null)
      }
      const found = event.entries.map((entry) => ({ ...entry, id: String(entry.id), favicon: null }))
      entries = append ? [...entries, ...found] : found
      next = event.next
      publish()
    } else if (event.type === 'Counted') {
      counting.get(event.request)?.(event.count)
      counting.delete(event.request)
    } else if (event.type === 'NotRemoved') {
      failed = true
      publish()
    } else if (event.type === 'Removed') {
      const { what } = event
      failed = false
      // От промежутка у страницы могли остаться другие посещения за день: список собирает ядро.
      if (what.kind === 'range') return reload()
      entries = entries.filter((entry) =>
        what.kind === 'site'
          ? entry.site !== what.site
          : entry.url !== what.url || dayStart(entry.at) !== dayStart(what.at),
      )
      if (!entries.length && next) reload()
      else publish()
    }
  }

  return { actions, receive, load: reload }
}
