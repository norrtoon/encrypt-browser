/**
 * Состояние вкладок для превью. Методы соответствуют командам ядра: add → NewTab, close → CloseTab, select → ActivateTab, applyOrder → MoveTab,
 * update — применение события TabUpdated. Компоненты сами модель не меняют:
 * они вызывают колбэки, а владелец решает, что делать. В приложении владелец — ядро
 * (../tabs.svelte.ts).
 */
import type { TabData, TabGroup } from '../types'

let counter = 0
export const newTabId = () => `t${++counter}`

export function blankTab(patch: Partial<TabData> = {}): TabData {
  return {
    id: newTabId(),
    title: '',
    url: '',
    favicon: null,
    siteColor: null,
    pinned: false,
    groupId: null,
    loading: false,
    audible: false,
    muted: false,
    aiControlled: false,
    canGoBack: false,
    canGoForward: false,
    blocked: 0,
    bookmarked: false,
    ...patch,
  }
}

export class TabsModel {
  tabs = $state<TabData[]>([])
  groups = $state<TabGroup[]>([])
  activeId = $state<string | null>(null)

  readonly active = $derived(this.tabs.find((t) => t.id === this.activeId) ?? null)

  constructor(tabs: TabData[] = [], groups: TabGroup[] = [], activeId?: string) {
    this.tabs = sortPinnedFirst(tabs)
    this.groups = groups
    this.activeId = activeId ?? this.tabs[0]?.id ?? null
  }

  get(id: string): TabData | undefined {
    return this.tabs.find((t) => t.id === id)
  }

  select(id: string) {
    if (this.get(id)) this.activeId = id
  }

  /** Новая вкладка: после закреплённых — в конец, иначе сразу после открывшей. */
  add(patch: Partial<TabData> = {}, opts: { after?: string; activate?: boolean } = {}): TabData {
    const tab = blankTab(patch)
    const afterIndex = opts.after ? this.tabs.findIndex((t) => t.id === opts.after) : -1
    if (afterIndex >= 0 && !tab.pinned) this.tabs.splice(afterIndex + 1, 0, tab)
    else this.tabs.push(tab)
    this.tabs = sortPinnedFirst(this.tabs)
    if (opts.activate ?? true) this.activeId = tab.id
    return this.get(tab.id)!
  }

  /** Закрывает вкладку; активной становится соседняя справа, затем слева. */
  close(id: string) {
    const index = this.tabs.findIndex((t) => t.id === id)
    if (index < 0) return
    this.tabs.splice(index, 1)
    if (this.activeId === id) {
      const next = this.tabs[index] ?? this.tabs[index - 1] ?? null
      this.activeId = next?.id ?? null
    }
  }

  update(id: string, patch: Partial<TabData>) {
    const tab = this.get(id)
    if (tab) Object.assign(tab, patch)
    if ('pinned' in patch) this.tabs = sortPinnedFirst(this.tabs)
  }

  /**
   * Новый порядок для подмножества вкладок (например, одной секции боковой панели):
   * вкладки из ids занимают те же места в общем списке, но в новом порядке.
   */
  applyOrder(ids: readonly string[]) {
    const set = new Set(ids)
    const slots = this.tabs.flatMap((t, i) => (set.has(t.id) ? [i] : []))
    if (slots.length !== ids.length) return
    const byId = new Map(this.tabs.map((t) => [t.id, t]))
    const next = [...this.tabs]
    slots.forEach((slot, k) => (next[slot] = byId.get(ids[k])!))
    this.tabs = next
  }

  /** Сдвигает вкладку на одну позицию среди соседей того же вида (для клавиатуры). */
  moveBy(id: string, delta: -1 | 1) {
    const tab = this.get(id)
    if (!tab) return
    const peers = this.tabs.filter((t) => t.pinned === tab.pinned && t.groupId === tab.groupId).map((t) => t.id)
    const i = peers.indexOf(id)
    const j = i + delta
    if (j < 0 || j >= peers.length) return
    ;[peers[i], peers[j]] = [peers[j], peers[i]]
    this.applyOrder(peers)
  }

  toggleGroup(id: string) {
    const group = this.groups.find((g) => g.id === id)
    if (group) group.collapsed = !group.collapsed
  }
}

function sortPinnedFirst(tabs: TabData[]): TabData[] {
  return [...tabs.filter((t) => t.pinned), ...tabs.filter((t) => !t.pinned)]
}
