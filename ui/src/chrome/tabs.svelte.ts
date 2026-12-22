/**
 * Вкладки окна. Источник правды — ядро (`encrypt_core::tabs`): интерфейс показывает
 * присланный список и шлёт команды. Обновляется событиями ядра, без таймеров.
 *
 * Единственное, что меняется до ответа ядра, — порядок при перетаскивании: иначе вкладка
 * на миг прыгала бы на старое место (`moveTab`).
 */
import { onEvent, send, type IpcEvent, type TabInfo } from './ipc'
import { applyMove, findMove, reorderSubset } from './order'
import type { ChromeActions, TabData } from './types'

export const browser = $state({
  tabs: [] as TabData[],
  activeId: null as string | null,
  /** Окно во весь экран: «светофора» в полосе вкладок нет. */
  fullscreen: false,
})

/** Вкладка ядра → данные для компонентов. Чего ядро ещё не умеет, то пусто. */
function toTabData(tab: TabInfo): TabData {
  return {
    id: String(tab.id),
    title: tab.title,
    url: tab.url,
    favicon: tab.favicon,
    siteColor: tab.siteColor,
    pinned: tab.pinned,
    groupId: null,
    loading: tab.loading,
    audible: tab.audible,
    muted: tab.muted,
    aiControlled: false,
    canGoBack: tab.canGoBack,
    canGoForward: tab.canGoForward,
    blocked: 0,
    bookmarked: false,
  }
}

/**
 * Перенос, на который ядро ещё не ответило. `left` — сколько событий TabsChanged с
 * другим порядком можно считать отправленными до переноса.
 */
let pending: { id: string; index: number; left: number } | null = null

function moveTab(id: string, index: number) {
  pending = { id, index, left: (pending?.left ?? 0) + 1 }
  browser.tabs = applyMove(browser.tabs, id, index)
  send({ type: 'MoveTab', id: Number(id), index })
}

function reorder(ids: readonly string[]) {
  const order = browser.tabs.map((tab) => tab.id)
  const move = findMove(order, reorderSubset(order, ids))
  if (move) moveTab(move.id, move.index)
}

export function receive(event: IpcEvent) {
  if (event.type === 'TabsChanged') {
    const known = new Map(browser.tabs.map((tab) => [tab.id, tab]))
    let next = event.tabs.map((info) => {
      const data = toTabData(info)
      const old = known.get(data.id)
      // Прежний объект сохраняем: перерисуются только изменившиеся поля.
      return old ? Object.assign(old, data) : data
    })
    if (pending) {
      const at = next.findIndex((tab) => tab.id === pending!.id)
      if (at < 0 || at === pending.index || pending.left-- <= 0) pending = null
      else next = applyMove(next, pending.id, pending.index)
    }
    browser.tabs = next
    browser.activeId = event.active === null ? null : String(event.active)
  } else if (event.type === 'TabUpdated') {
    const tab = browser.tabs.find((tab) => tab.id === String(event.tab.id))
    if (tab) Object.assign(tab, toTabData(event.tab))
  } else if (event.type === 'FullscreenChanged') {
    browser.fullscreen = event.fullscreen
  }
}

onEvent(receive)

/** Действия интерфейса → команды ядра. Чего здесь нет, того нет и в интерфейсе. */
export const actions: ChromeActions = {
  onselect: (id, options) =>
    send({ type: 'ActivateTab', id: Number(id), keepFocus: options?.keepFocus ?? false }),
  onclose: (id) => send({ type: 'CloseTab', id: Number(id) }),
  onadd: () => send({ type: 'NewTab' }),
  onreorder: reorder,
  ondragout: (id, x, y) =>
    send({ type: 'DropTab', id: Number(id), x: Math.round(x), y: Math.round(y) }),
  onplace: moveTab,
  onmove: (id, delta) => {
    const from = browser.tabs.findIndex((tab) => tab.id === id)
    const neighbor = browser.tabs[from + delta]
    // Закреплённые и обычные вкладки не смешиваются.
    if (from >= 0 && neighbor?.pinned === browser.tabs[from].pinned) moveTab(id, from + delta)
  },
  ontogglemute: (id) => {
    const tab = browser.tabs.find((tab) => tab.id === id)
    if (tab) send({ type: 'SetTabMuted', id: Number(id), muted: !tab.muted })
  },
  ontabmenu: (id, x, y) =>
    send({ type: 'ShowTabMenu', id: Number(id), x: Math.round(x), y: Math.round(y) }),
  onback: () => send({ type: 'Back' }),
  onforward: () => send({ type: 'Forward' }),
  onreload: () => send({ type: 'Reload' }),
  onstop: () => send({ type: 'Stop' }),
  onnavigate: (input) => send({ type: 'Navigate', url: input }),
}
