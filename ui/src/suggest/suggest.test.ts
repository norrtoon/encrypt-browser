import { describe, expect, test, vi } from 'vitest'
import type { Command } from '../chrome/ipc'
import { address, listHeight } from './suggest'
import { Suggestions } from './suggestions.svelte'

const item = (host: string) => ({ kind: 'history' as const, title: host, url: `https://${host}/`, favicon: null })

function setup() {
  const sent: Command[] = []
  const popup = { show: vi.fn(async () => {}), hide: vi.fn() }
  const list = new Suggestions((c) => sent.push(c), popup, (() => {}) as never)
  const last = () => sent.findLast((c) => c.type === 'Suggest')!
  const answer = (batch: number, hosts: string[], request = last().request) =>
    list.receive({ type: 'Suggestions', request, batch, items: hosts.map(item) })
  list.start(() => ({ left: 10, bottom: 75, width: 500 }) as DOMRect)
  return { list, sent, popup, answer }
}

describe('подсказки адресной строки', () => {
  test('список открывается без выбранной строки: Enter остаётся за набранным', () => {
    const { list, popup, answer } = setup()
    list.input(' а ')
    expect(list.open).toBe(false)
    answer(1, ['a.example', 'b.example'])
    expect([list.open, list.selected, list.query, list.pick(false)]).toEqual([true, -1, 'а', false])
    expect(popup.show).toHaveBeenLastCalledWith(expect.anything(), { list }, { x: 10, y: 82, width: 500, height: listHeight(2) })
  })

  test('стрелки ходят по кругу через «ничего»', () => {
    const { list, answer } = setup()
    list.input('а')
    answer(1, ['a.example', 'b.example'])
    const seen = [1, 1, 1, -1, -1].map((delta) => (list.move(delta as 1 | -1), list.selected))
    expect(seen).toEqual([0, 1, -1, 1, 0])
    expect(list.spoken).toBe('a.example, из истории, 1 из 2')
  })

  test('открывается строка того списка, который видно', () => {
    const { list, sent, popup, answer } = setup()
    list.input('а')
    answer(1, ['a.example'])
    list.move(1)
    // Историю удалили в другом окне: список сменился, выбор снят.
    answer(2, ['b.example'])
    expect(list.selected).toBe(-1)
    list.move(1)
    expect(list.pick(true)).toBe(true)
    expect(sent.at(-1)).toEqual({ type: 'OpenSuggestion', batch: 2, index: 0, newTab: true })
    expect([list.open, popup.hide.mock.calls.length]).toEqual([false, 1])
  })

  test('запоздавший ответ закрытый список не открывает', () => {
    const { list, answer } = setup()
    list.input('а')
    list.input('аб')
    answer(1, ['a.example'], 1)
    expect(list.open).toBe(false)
    list.close()
    answer(2, ['a.example'])
    expect(list.open).toBe(false)
    list.input('абв')
    list.stop()
    answer(3, ['a.example'])
    expect(list.open).toBe(false)
  })

  test('пустой ответ, пустая строка и ядро закрывают список', () => {
    const { list, answer } = setup()
    const show = (batch: number) => {
      list.input('а')
      answer(batch, ['a.example'])
      expect(list.open).toBe(true)
    }
    show(1)
    answer(2, [])
    expect(list.open).toBe(false)
    show(3)
    list.input('  ')
    expect(list.open).toBe(false)
    show(4)
    list.receive({ type: 'PopupHidden' })
    expect(list.open).toBe(false)
  })

  test('адрес читается по-русски, скрытых символов нет', () => {
    expect(address('https://www.a.example/%D0%B1?x=%2F')).toBe('a.example/б?x=%2F')
    expect(address('https://a.example/%E2%80%AEgpj')).toBe('a.example/⟨U+202E⟩gpj')
    expect(address('https://a.example/%FF')).toBe('a.example/%FF')
  })
})

test('поздние поисковые подсказки не сбрасывают выбор и имеют разные ключи', () => {
  const { list, sent, answer } = setup()
  list.input('погода')
  answer(1, ['a.example'])
  list.move(1)
  const request = sent.findLast((c) => c.type === 'Suggest')!.request
  const searches = ['погода завтра', 'погода сегодня'].map((title) => ({ kind: 'search' as const, title, url: '', favicon: null }))
  list.receive({ type: 'Suggestions', request, batch: 2, items: [item('a.example'), ...searches] })
  expect(list.selected).toBe(0)
  expect(new Set(list.items.map((i) => i.id)).size).toBe(3)
  list.move(1)
  expect(list.pick(false)).toBe(true)
  expect(sent).toContainEqual({ type: 'OpenSuggestion', batch: 2, index: 1, newTab: false })
})
