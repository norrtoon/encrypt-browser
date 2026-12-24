/** Выдуманные история, закладки и загрузки для превью. Работают как ядро, но в памяти. */
import { SITES } from '../../chrome/preview/sites'
import type { Download } from '../../downloads/types'
import type { Bookmark, HistoryEntry, LibraryActions, LibrarySection, TimeRange } from '../types'

/** Постоянный «сейчас»: снимки экрана не зависят от дня. */
export const NOW = new Date(2026, 11, 24, 18, 40).getTime()

const LONG = 'Очень длинный заголовок страницы, который не помещается ни в одну строку и должен обрезаться многоточием, а не ломать список'
const PATHS = ['', 'guide/start', 'tours/lofoten?from=menu', 'inbox/42', 'recipes/pie#comments']

/** Как у ядра: показываем частями. */
const PAGE = 200

function makeHistory(n: number): HistoryEntry[] {
  const out: HistoryEntry[] = []
  let at = NOW - 4 * 60_000
  for (let i = 0; i < n; i++) {
    const s = SITES[(i * 7) % SITES.length]
    out.push({
      id: `h${i}`,
      url: `https://${s.host}/${PATHS[i % PATHS.length]}`,
      title: i % 23 === 5 ? LONG : i % 17 === 3 ? '' : i % 31 === 9 ? 'txt.\u202egpj <b>не разметка</b>' : s.title,
      site: s.host.replace(/^www\./, ''),
      favicon: null,
      at,
    })
    at -= (3 + ((i * 37) % 50)) * 60_000
  }
  return out
}

function makeBookmarks(n: number): Bookmark[] {
  if (!n) return []
  const folder = (id: string, title: string, parent: string | null = null): Bookmark => ({ id, parent, title, url: null, favicon: null })
  const link = (id: string, i: number, parent: string | null = null): Bookmark => {
    const s = SITES[i % SITES.length]
    return { id, parent, title: i % 9 === 7 ? LONG : s.title, url: `https://${s.host}/${PATHS[i % PATHS.length]}`, favicon: null }
  }
  const out = [
    folder('work', 'Работа'),
    folder('project', 'Проект «Север»', 'work'),
    folder('docs', 'Документы и длинное название папки, которое не помещается', 'project'),
    folder('food', 'Рецепты'),
    folder('empty', 'Разобрать'),
    link('w1', 2, 'work'),
    link('w2', 5, 'work'),
    link('p1', 0, 'project'),
    link('d1', 3, 'docs'),
    link('f1', 7, 'food'),
  ]
  for (let i = 0; i < n; i++) out.push(link(`b${i}`, i))
  return out
}

const MB = 1_000_000

export function makeDownloads(n: number): Download[] {
  const base = { speed: null, host: 'files.example.com' }
  const out: Download[] = [
    { ...base, id: 'l1', name: 'ubuntu-26.10-desktop-arm64.iso', received: 2310 * MB, total: 5870 * MB, speed: 21 * MB, state: 'running' },
    { ...base, id: 'l2', name: 'Отчёт за год.pdf', received: 14.2 * MB, total: null, speed: 2 * MB, state: 'running' },
    { ...base, id: 'l3', name: 'архив фотографий с поездки на север, часть 2 из 14, полный размер.zip', received: 410 * MB, total: 980 * MB, state: 'paused' },
    { ...base, id: 'l4', name: 'installer\u202egpj.dmg', host: 'free-apps.example', received: 8 * MB, total: 8 * MB, state: 'dangerous' },
    { ...base, id: 'l5', name: 'Смета.xlsx', received: 84_200, total: 84_200, state: 'done' },
    { ...base, id: 'l6', name: 'video.mp4', received: 120 * MB, total: 640 * MB, state: 'failed', error: 'network' },
    { ...base, id: 'l7', name: 'Билеты.pdf', received: 312_000, total: 312_000, state: 'done', gone: true },
    { ...base, id: 'l8', name: 'theme.zip', received: 0, total: 2 * MB, state: 'cancelled' },
  ]
  for (let i = out.length; i < n; i++)
    out.push({ ...base, id: `l${i + 1}`, name: `Документ ${i}.pdf`, received: i * 1300, total: i * 1300, state: 'done' })
  return out.slice(0, n)
}

export class FakeLibrary {
  section = $state<LibrarySection>('history')
  last = $state('')
  /** Не глубокие прокси: записей тысячи. */
  #history = $state.raw<HistoryEntry[]>([])
  #query = $state('')
  #loaded = $state(PAGE)
  bookmarks = $state.raw<Bookmark[]>([])
  downloads = $state.raw<Download[]>([])
  #removed: Bookmark[] | null = null
  #ids = 0

  readonly #found = $derived.by(() => {
    const words = this.#query.toLowerCase().split(/\s+/).filter(Boolean)
    return words.length
      ? this.#history.filter((e) => words.every((w) => `${e.title} ${e.url}`.toLowerCase().includes(w)))
      : this.#history
  })
  readonly data = $derived({
    history: { entries: this.#found.slice(0, this.#loaded), more: this.#found.length > this.#loaded },
    bookmarks: this.bookmarks,
    downloads: this.downloads,
  })

  constructor(section: LibrarySection, amount: number) {
    this.section = section
    this.#history = makeHistory(amount)
    this.bookmarks = makeBookmarks(amount)
    this.downloads = makeDownloads(amount)
  }

  #inRange = (r: TimeRange) => (e: HistoryEntry) => (r.from === null || e.at >= r.from) && (r.to === null || e.at < r.to)

  #patch(id: string, patch: Partial<Download>) {
    this.downloads = this.downloads.map((d) => (d.id === id ? { ...d, ...patch } : d))
  }

  /** Всё содержимое папки, вместе с ней. */
  #branch(id: string): Set<string> {
    const out = new Set([id])
    // Папка может стоять в списке раньше родителя: идём, пока что-то добавляется.
    for (let size = 0; size !== out.size; ) {
      size = out.size
      for (const b of this.bookmarks) if (b.parent !== null && out.has(b.parent)) out.add(b.id)
    }
    return out
  }

  readonly actions: Required<LibraryActions> = {
    onsection: (section) => (this.section = section),
    history: {
      onopen: (url, { newTab }) => (this.last = `открыть${newTab ? ' в новой вкладке' : ''} ${url}`),
      onsearch: (query) => {
        this.#query = query
        this.#loaded = PAGE
      },
      onmore: () => (this.#loaded += PAGE),
      onremove: (id) => (this.#history = this.#history.filter((e) => e.id !== id)),
      onremovesite: (site) => (this.#history = this.#history.filter((e) => e.site !== site)),
      onremoverange: (range) => {
        const hit = this.#inRange(range)
        this.#history = this.#history.filter((e) => !hit(e))
      },
      oncount: async (range) => this.#history.filter(this.#inRange(range)).length,
    },
    bookmarks: {
      onopen: (url, { newTab }) => (this.last = `открыть${newTab ? ' в новой вкладке' : ''} ${url}`),
      onsave: (draft) => {
        const old = this.bookmarks.find((b) => b.id === draft.id)
        const next: Bookmark = { ...draft, id: old?.id ?? `new${++this.#ids}`, favicon: old?.favicon ?? null }
        this.bookmarks =
          old && old.parent === draft.parent
            ? this.bookmarks.map((b) => (b === old ? next : b))
            : [...this.bookmarks.filter((b) => b !== old), next]
      },
      onremove: (id) => {
        this.#removed = this.bookmarks
        const gone = this.#branch(id)
        this.bookmarks = this.bookmarks.filter((b) => !gone.has(b.id))
      },
      onundo: () => {
        if (this.#removed) this.bookmarks = this.#removed
        this.#removed = null
      },
      onreorder: (id, delta) => {
        const all = [...this.bookmarks]
        const i = all.findIndex((b) => b.id === id)
        let j = i + delta
        while (all[j] && all[j].parent !== all[i].parent) j += delta
        if (!all[j]) return
        ;[all[i], all[j]] = [all[j], all[i]]
        this.bookmarks = all
      },
    },
    downloads: {
      onpause: (id) => this.#patch(id, { state: 'paused', speed: null }),
      onresume: (id) => this.#patch(id, { state: 'running', speed: 5 * MB }),
      oncancel: (id) => this.#patch(id, { state: 'cancelled' }),
      onretry: (id) => this.#patch(id, { state: 'running', received: 0, speed: 5 * MB, gone: false }),
      onopen: (id) => (this.last = `открыть файл ${id}`),
      onreveal: (id) => (this.last = `показать в Finder ${id}`),
      onkeep: (id) => this.#patch(id, { state: 'done' }),
      ondiscard: (id) => (this.downloads = this.downloads.filter((d) => d.id !== id)),
      onforget: (id) => (this.downloads = this.downloads.filter((d) => d.id !== id)),
      onclear: () =>
        (this.downloads = this.downloads.filter((d) => ['running', 'paused', 'dangerous'].includes(d.state))),
    },
  }
}
