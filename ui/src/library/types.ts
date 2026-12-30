/**
 * Данные и действия страниц «История», «Закладки» и «Загрузки». Хранит и меняет всё владелец
 * (ядро): страница показывает присланное и сообщает, что сделал пользователь.
 */
import type { Download, DownloadActions } from '../downloads/types'

export type LibrarySection = 'history' | 'bookmarks' | 'downloads'

export interface OpenOptions {
  /** Cmd+клик, средняя кнопка или пункт меню. */
  newTab: boolean
}

export interface HistoryEntry {
  id: string
  url: string
  /** Недоверенный текст страницы, может быть пустым. */
  title: string
  /** Что удалит `onremovesite`: домен без `www.` и порта. */
  site: string
  favicon: string | null
  /** Время посещения, мс. */
  at: number
}

/** Промежуток [from, to), мс. null — без границы. */
export interface TimeRange {
  from: number | null
  to: number | null
}

export interface HistoryData {
  /** Уже загруженная часть, от новых к старым. */
  entries: HistoryEntry[]
  /** Есть записи старше: их попросят через `onmore`, когда до них долистают. */
  more: boolean
  /** Последнее удаление не вышло. */
  failed?: boolean
}

export interface HistoryActions {
  onopen: (url: string, options: OpenOptions) => void
  onsearch: (query: string) => void
  onmore: () => void
  onremove: (id: string) => void
  /** Все записи сайта: с `www.` и без, на любом порту. Другие поддомены остаются. */
  onremovesite: (site: string) => void
  onremoverange: (range: TimeRange) => void
  /** Сколько строк списка попадает в промежуток. */
  oncount: (range: TimeRange) => Promise<number>
}

/** Закладка или папка (`url === null`). Порядок в списке — порядок внутри папки. */
export interface Bookmark {
  id: string
  /** null — верхний уровень. */
  parent: string | null
  title: string
  url: string | null
  favicon: string | null
}

export interface BookmarkDraft {
  /** null — новая. */
  id: string | null
  parent: string | null
  title: string
  /** null — папка. */
  url: string | null
}

export type BookmarkEdit =
  | ({ kind: 'Save' } & BookmarkDraft)
  | { kind: 'Remove'; id: string }
  | { kind: 'Reorder'; id: string; delta: -1 | 1 }
  | { kind: 'Undo' }

export interface BookmarkActions {
  onopen: (url: string, options: OpenOptions) => void
  onsave: (draft: BookmarkDraft) => void
  /** Удаляет сразу; папку — вместе с содержимым. */
  onremove: (id: string) => void
  /** Возвращает последнее удалённое на прежнее место. */
  onundo: () => void
  onreorder: (id: string, delta: -1 | 1) => void
}

/** Раздел виден, только если для него есть данные: загрузок в ядре пока нет. */
export interface LibraryData {
  history: HistoryData
  bookmarks?: Bookmark[]
  downloads?: Download[]
}

export interface LibraryActions {
  onsection: (section: LibrarySection) => void
  history: HistoryActions
  bookmarks?: BookmarkActions
  downloads?: DownloadActions
}
