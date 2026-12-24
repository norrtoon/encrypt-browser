import { describe, expect, test } from 'vitest'
import { blankTab, TabsModel } from './preview/model.svelte'
import { displayTitle, inputToUrl, internalPage, urlParts } from './url'

const SEARCH = 'https://search.example.com/?q=%s'

describe('адрес', () => {
  test('разбор: замок, домен без www, приглушённый остаток', () => {
    expect(urlParts('https://www.aurora-travel.com/tours/lofoten?x=1#top')).toEqual({
      secure: true,
      host: 'aurora-travel.com',
      rest: '/tours/lofoten?x=1#top',
    })
    expect(urlParts('http://example.org/')).toEqual({ secure: false, host: 'example.org', rest: '' })
    expect(urlParts('не адрес')).toBeNull()
  })

  test('ввод в адресной строке: адрес, домен или поиск', () => {
    expect(inputToUrl('https://example.org/a', SEARCH)).toBe('https://example.org/a')
    expect(inputToUrl('example.org/path', SEARCH)).toBe('https://example.org/path')
    expect(inputToUrl('localhost:5173', SEARCH)).toBe('https://localhost:5173/')
    expect(inputToUrl('как выбрать браузер', SEARCH)).toBe(
      'https://search.example.com/?q=%D0%BA%D0%B0%D0%BA%20%D0%B2%D1%8B%D0%B1%D1%80%D0%B0%D1%82%D1%8C%20%D0%B1%D1%80%D0%B0%D1%83%D0%B7%D0%B5%D1%80',
    )
    expect(inputToUrl('   ', SEARCH)).toBeNull()
  })

  test('служебная страница узнаётся только по точному адресу', () => {
    expect(internalPage('encrypt://settings')).toEqual({ name: 'Настройки', icon: 'gear' })
    expect(displayTitle('', 'encrypt://settings')).toBe('Настройки')
    for (const url of ['https://settings/', 'encrypt://settings.evil', 'https://a.example/encrypt://settings', 'constructor', ''])
      expect(internalPage(url)).toBeNull()
  })

  test('заголовок вкладки: заголовок, домен или «Новая вкладка»', () => {
    expect(displayTitle('Почта', 'https://mail.example.com/')).toBe('Почта')
    expect(displayTitle('', 'https://mail.example.com/')).toBe('mail.example.com')
    expect(displayTitle('', '')).toBe('Новая вкладка')
    // Символы, которые разворачивают текст, в заголовок не попадают.
    expect(displayTitle('\u202etxt\u200b', '')).toBe('txt')
    expect(displayTitle('\u200b', 'https://a.example/')).toBe('a.example')
  })
})

const ids = (m: TabsModel) => m.tabs.map((t) => t.title)

function model() {
  const tabs = ['A', 'B', 'C', 'D'].map((title) => blankTab({ title }))
  tabs.push(blankTab({ title: 'P', pinned: true }))
  return new TabsModel(tabs, [], tabs[1].id)
}

describe('модель вкладок', () => {
  test('закреплённые всегда в начале', () => {
    expect(ids(model())).toEqual(['P', 'A', 'B', 'C', 'D'])
  })

  test('закрытие активной выбирает соседнюю справа, затем слева', () => {
    const m = model()
    m.close(m.activeId!)
    expect(m.active?.title).toBe('C')
    m.select(m.tabs.at(-1)!.id)
    m.close(m.activeId!)
    expect(m.active?.title).toBe('C')
  })

  test('новая вкладка после указанной и становится активной', () => {
    const m = model()
    const tab = m.add({ title: 'N' }, { after: m.activeId! })
    expect(ids(m)).toEqual(['P', 'A', 'B', 'N', 'C', 'D'])
    expect(m.activeId).toBe(tab.id)
  })

  test('новый порядок подмножества не трогает остальные места', () => {
    const m = model()
    const [, a, b, c] = m.tabs
    m.applyOrder([c.id, a.id, b.id])
    expect(ids(m)).toEqual(['P', 'C', 'A', 'B', 'D'])
  })

  test('сдвиг с клавиатуры — только среди соседей того же вида', () => {
    const m = model()
    const a = m.tabs[1]
    m.moveBy(a.id, -1) // левее только закреплённая — не меняется
    expect(ids(m)).toEqual(['P', 'A', 'B', 'C', 'D'])
    m.moveBy(a.id, 1)
    expect(ids(m)).toEqual(['P', 'B', 'A', 'C', 'D'])
  })
})
