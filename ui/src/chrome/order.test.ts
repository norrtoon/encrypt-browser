import { beforeEach, describe, expect, test, vi } from 'vitest'
import type { Command, TabInfo } from './ipc'
import { applyMove, findMove, reorderSubset } from './order'

describe('перенос вкладки', () => {
  const order = ['a', 'b', 'c', 'd', 'e']

  test('findMove находит один перенос, applyMove его повторяет', () => {
    for (const id of order) {
      for (let index = 0; index < order.length; index++) {
        const after = applyMove(order.map((id) => ({ id })), id, index).map((x) => x.id)
        const move = findMove(order, after)
        if (order.indexOf(id) === index) expect(move).toBeNull()
        else expect(applyMove(order.map((id) => ({ id })), move!.id, move!.index).map((x) => x.id)).toEqual(after)
      }
    }
  })

  test('порядок части списка не трогает остальные места', () => {
    expect(reorderSubset(order, ['e', 'c', 'd'])).toEqual(['a', 'b', 'e', 'c', 'd'])
    // Вкладку закрыли, пока её тащили: порядок не меняем.
    expect(reorderSubset(order, ['x', 'c'])).toEqual(order)
  })
})

describe('события ядра', () => {
  const sent: Command[] = []
  vi.stubGlobal('window', { encryptIpc: { send: (json: string) => sent.push(JSON.parse(json)) } })

  const info = (id: number, patch: Partial<TabInfo> = {}): TabInfo => ({
    id, url: '', title: `T${id}`, favicon: null, siteColor: null, loading: false,
    canGoBack: false, canGoForward: false, pinned: false, audible: false, muted: false, ...patch,
  })
  const load = async () => {
    vi.resetModules()
    const m = await import('./tabs.svelte')
    const tabs = (...ids: number[]) =>
      m.receive({ type: 'TabsChanged', tabs: ids.map((id) => info(id, { pinned: id === 9 })), active: ids[0] })
    return { ...m, tabs, ids: () => m.browser.tabs.map((t) => t.id).join('') }
  }
  beforeEach(() => void (sent.length = 0))

  test('перетаскивание: порядок меняется сразу, опоздавшее событие не возвращает вкладку назад', async () => {
    const m = await load()
    m.tabs(1, 2, 3)
    m.actions.onreorder(['2', '3', '1'])
    expect(sent).toEqual([{ type: 'MoveTab', id: 1, index: 2 }])
    expect(m.ids()).toBe('231')
    m.tabs(1, 2, 3) // отправлено ядром до MoveTab
    expect(m.ids()).toBe('231')
    m.tabs(2, 3, 1) // ответ ядра
    m.tabs(3, 2, 1) // дальше порядок задаёт только ядро
    expect(m.ids()).toBe('321')
  })

  test('если ядро решило иначе, побеждает ядро', async () => {
    const m = await load()
    m.tabs(1, 2, 3)
    m.actions.onreorder(['2', '3', '1'])
    m.tabs(1, 2, 3)
    m.tabs(1, 2, 3)
    expect(m.ids()).toBe('123')
  })

  test('перенос с клавиатуры не смешивает закреплённые и обычные', async () => {
    const m = await load()
    m.tabs(9, 1, 2)
    m.actions.onmove('1', -1)
    m.actions.onmove('2', 1)
    expect(sent).toEqual([])
    m.actions.onmove('1', 1)
    expect(sent).toEqual([{ type: 'MoveTab', id: 1, index: 2 }])
  })

  test('звезда обновляется при смене адреса и после правки в другом окне', async () => {
    const m = await load()
    const url = 'https://example.org/'
    m.receive({ type: 'Bookmarks', items: [{ id: '1', title: 'Сайт', parent: null, url }] })
    m.receive({ type: 'TabsChanged', tabs: [info(1, { url })], active: 1 })
    expect(m.browser.tabs[0]?.bookmarked).toBe(true)
    m.receive({ type: 'TabUpdated', tab: info(1, { url: url + 'other' }) })
    expect(m.browser.tabs[0]?.bookmarked).toBe(false)
    m.receive({ type: 'TabUpdated', tab: info(1, { url }) })
    m.receive({ type: 'Bookmarks', items: [] })
    expect(m.browser.tabs[0]?.bookmarked).toBe(false)
  })

  test('при открытии новой вкладки не мелькают индикатор и кнопка остановки', async () => {
    const m = await load()
    m.receive({ type: 'TabsChanged', tabs: [info(1, { loading: true })], active: 1 })
    expect(m.browser.tabs[0]?.loading).toBe(false)
    m.receive({ type: 'TabUpdated', tab: info(1, { url: 'https://example.org/', loading: true }) })
    expect(m.browser.tabs[0]?.loading).toBe(true)
  })

  test('TabUpdated меняет одну вкладку', async () => {
    const m = await load()
    m.tabs(1, 2)
    m.receive({ type: 'TabUpdated', tab: info(2, { title: 'Новый', url: 'https://example.org/', loading: true }) })
    expect(m.browser.tabs.map((t) => [t.title, t.loading])).toEqual([['T1', false], ['Новый', true]])
  })
})
