/**
 * Фиктивный «движок» для превью: имитирует то, что на этапе 1 будет делать ядро
 * (навигация, история, загрузка, события TabUpdated). Таймеры живут только
 * во время имитации загрузки — в покое ничего не запущено.
 */
import { blankTab, TabsModel } from './model.svelte'
import type { ChromeActions, TabData, TabGroup } from '../types'
import { inputToUrl } from '../url'
import { SEARCH_URL, site, siteFor, SITES } from './sites'

const LOAD_MS = 900

interface History {
  back: string[]
  forward: string[]
}

export class FakeEngine {
  readonly model: TabsModel
  sidebarCollapsed = $state(false)
  aiPanelOpen = $state(false)
  /** Последнее действие — показывается в превью вместо настоящих меню. */
  lastAction = $state('')

  private history = new Map<string, History>()
  private timers = new Map<string, ReturnType<typeof setTimeout>>()

  constructor(model: TabsModel) {
    this.model = model
  }

  private hist(id: string): History {
    let h = this.history.get(id)
    if (!h) this.history.set(id, (h = { back: [], forward: [] }))
    return h
  }

  private syncNav(id: string) {
    const h = this.hist(id)
    this.model.update(id, { canGoBack: h.back.length > 0, canGoForward: h.forward.length > 0 })
  }

  /** Начать «загрузку» адреса во вкладке. */
  load(id: string, url: string) {
    clearTimeout(this.timers.get(id))
    const s = siteFor(url)
    this.model.update(id, { url, loading: true, title: s?.title ?? '', blocked: 0 })
    this.timers.set(
      id,
      setTimeout(() => {
        this.timers.delete(id)
        this.model.update(id, { loading: false, siteColor: s?.color ?? null, blocked: s?.blocked ?? 0, title: s?.title ?? new URL(url).host })
      }, LOAD_MS),
    )
  }

  stop(id: string) {
    clearTimeout(this.timers.get(id))
    this.timers.delete(id)
    this.model.update(id, { loading: false })
  }

  readonly actions: ChromeActions = {
    onselect: (id) => this.model.select(id),
    onclose: (id) => {
      this.stop(id)
      this.history.delete(id)
      this.model.close(id)
    },
    onadd: () => {
      this.model.add({}, { activate: true })
    },
    onreorder: (ids) => this.model.applyOrder(ids),
    onmove: (id, delta) => this.model.moveBy(id, delta),
    ontogglemute: (id) => {
      const t = this.model.get(id)
      if (t) this.model.update(id, { muted: !t.muted })
    },
    ontogglegroup: (id) => this.model.toggleGroup(id),
    ontogglesidebar: () => (this.sidebarCollapsed = !this.sidebarCollapsed),
    onback: () => this.go(-1),
    onforward: () => this.go(1),
    onreload: () => {
      const t = this.model.active
      if (t?.url) this.load(t.id, t.url)
    },
    onstop: () => {
      const t = this.model.active
      if (t) this.stop(t.id)
    },
    onnavigate: (input) => {
      const t = this.model.active
      const url = inputToUrl(input, SEARCH_URL)
      if (!t || !url) return
      const h = this.hist(t.id)
      if (t.url) h.back.push(t.url)
      h.forward = []
      this.load(t.id, url)
      this.syncNav(t.id)
    },
    onbookmark: () => {
      const t = this.model.active
      if (t) this.model.update(t.id, { bookmarked: !t.bookmarked })
    },
    onblocker: () => (this.lastAction = 'Открыть панель блокировщика'),
    onai: () => (this.aiPanelOpen = !this.aiPanelOpen),
    onmenu: () => (this.lastAction = 'Открыть меню'),
    onstopai: () => {
      const t = this.model.active
      if (t) this.model.update(t.id, { aiControlled: false })
    },
  }

  private go(dir: -1 | 1) {
    const t = this.model.active
    if (!t) return
    const h = this.hist(t.id)
    const from = dir < 0 ? h.back : h.forward
    const to = dir < 0 ? h.forward : h.back
    const url = from.pop()
    if (!url) return
    to.push(t.url)
    this.load(t.id, url)
    this.syncNav(t.id)
  }
}

/* ------------------------------------------------------------------ */
/* Сценарии превью                                                      */
/* ------------------------------------------------------------------ */

const fromSite = (host: string, patch: Partial<TabData> = {}): TabData => {
  const s = site(host)
  return blankTab({ url: `https://${s.host}/`, title: s.title, siteColor: s.color, blocked: s.blocked, ...patch })
}

export type Scenario = 'default' | 'many' | 'loading' | 'settings'

export function scenario(name: Scenario): { tabs: TabData[]; groups: TabGroup[]; activeIndex: number } {
  const groups: TabGroup[] = [{ id: 'work', title: 'Работа', collapsed: false }]
  const tabs: TabData[] = [
    fromSite('mail.example.com', { pinned: true }),
    fromSite('calendar.example.com', { pinned: true }),
    fromSite('docs.lumen.dev', { groupId: 'work', url: 'https://docs.lumen.dev/guide/getting-started?lang=ru#install' }),
    fromSite('tracker.lumen.dev', { groupId: 'work', aiControlled: true }),
    fromSite('aurora-travel.com', { url: 'https://www.aurora-travel.com/tours/lofoten/winter-2027', bookmarked: true, canGoBack: true }),
    fromSite('ember.studio', { audible: true }),
    fromSite('kitchen-stories.ru', { url: 'http://kitchen-stories.ru/recipes/lingonberry-pie' }),
    fromSite('notes.example.org'),
  ]
  if (name === 'many') {
    for (let i = 0; i < 22; i++) {
      const s = SITES[(i + 6) % SITES.length]
      tabs.push(fromSite(s.host))
    }
  }
  if (name === 'loading') {
    for (const t of tabs.slice(4, 7)) t.loading = true
  }
  if (name === 'settings') tabs.splice(4, 0, blankTab({ url: 'encrypt://settings', title: 'Настройки' }))
  return { tabs, groups, activeIndex: 4 }
}
