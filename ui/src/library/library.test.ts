import { describe, expect, test } from 'vitest'
import { extension, splitName, statusText, summarize } from '../downloads/progress'
import type { Download } from '../downloads/types'
import { decisionsFor, requestText } from '../permissions/types'
import { mark } from '../suggest/suggest'
import { bytes, count, dayStart, dayTitle, safeHref, timeLeft } from '../text'
import { rangeOf } from './ranges'
import { bookmarkUrl, buildTree, folderOptions, linksIn, pathTo, searchBookmarks } from './tree'
import type { Bookmark } from './types'

const NOW = new Date(2026, 11, 24, 18, 40).getTime()

describe('текст', () => {
  test('размеры как в Finder, без «1 000 МБ»', () => {
    expect([0, 999, 84_200, 14_200_000, 999_960, 999_960_000, 5_870_000_000].map(bytes)).toEqual([
      '0 Б', '999 Б', '84 КБ', '14,2 МБ', '1 МБ', '1 ГБ', '5,9 ГБ',
    ])
  })

  test('формы слов', () => {
    expect([1, 3, 11, 21].map((n) => count(n, 'запись', 'записи', 'записей'))).toEqual([
      '1 запись', '3 записи', '11 записей', '21 запись',
    ])
  })

  test('осталось', () => {
    expect([2, 58, 90, 4800, 3600, Infinity].map(timeLeft)).toEqual([
      'осталось 5 с', 'осталось 60 с', 'осталось 2 мин', 'осталось 1 ч 20 мин', 'осталось 1 ч', '',
    ])
  })

  test('дни по местному времени', () => {
    expect(dayTitle(dayStart(NOW), NOW)).toBe('Сегодня')
    expect(dayTitle(dayStart(NOW) - 1, NOW)).toBe('Вчера')
    expect(dayTitle(new Date(2026, 11, 20, 1).getTime(), NOW)).toBe('Воскресенье, 20 декабря')
    expect(dayTitle(new Date(2025, 11, 20).getTime(), NOW)).toMatch(/^20 декабря 2025/)
  })

  test('ссылкой становится только http(s)', () => {
    expect(safeHref('https://a.example/')).toBe('https://a.example/')
    for (const bad of ['javascript:alert(1)', 'data:text/html,x', 'file:///etc', ' https://a', 'https://'])
      expect(safeHref(bad)).toBeUndefined()
  })
})

describe('очистка истории', () => {
  test('промежутки', () => {
    expect(rangeOf('hour', NOW)).toEqual({ from: NOW - 3_600_000, to: null })
    expect(rangeOf('week', NOW)?.from).toBe(new Date(2026, 11, 18).getTime())
    expect(rangeOf('all', NOW)).toEqual({ from: null, to: null })
  })

  test('даты: оба дня включительно, перепутанные не подходят', () => {
    expect(rangeOf('dates', NOW, { from: '2026-12-01', to: '2026-12-01' })).toEqual({
      from: new Date(2026, 11, 1).getTime(),
      to: new Date(2026, 11, 2).getTime(),
    })
    expect(rangeOf('dates', NOW, { from: '2026-12-02', to: '2026-12-01' })).toBeNull()
    expect(rangeOf('dates', NOW, { from: '', to: '2026-12-01' })).toBeNull()
  })
})

describe('закладки', () => {
  const b = (id: string, parent: string | null, url: string | null = null): Bookmark => ({ id, parent, title: id, url, favicon: null })
  const list = [b('a', null), b('b', 'a'), b('x', 'b', 'https://ёлка.example/'), b('y', 'a', 'https://y.example/'), b('c', null)]
  const tree = buildTree(list)

  test('путь, счёт и папки для переноса', () => {
    expect(pathTo(new Map(list.map((n) => [n.id, n])), 'b').map((n) => n.id)).toEqual(['a', 'b'])
    expect(linksIn(tree, 'a')).toBe(2)
    expect(folderOptions(tree).map((f) => [f.id, f.depth])).toEqual([[null, 0], ['a', 1], ['b', 2], ['c', 1]])
    expect(folderOptions(tree, 'a').map((f) => f.id)).toEqual([null, 'c'])
  })

  test('поиск по всем папкам, ё = е', () => {
    expect(searchBookmarks(list, 'елка').map((n) => n.id)).toEqual(['x'])
  })

  test('адрес', () => {
    expect(bookmarkUrl(' example.org/a ')).toBe('https://example.org/a')
    expect(bookmarkUrl('localhost:3000')).toBe('https://localhost:3000/')
    for (const bad of ['', 'слово', 'два слова', 'javascript:alert(1)', 'ftp://a.example', 'https://u:p@a.example'])
      expect(bookmarkUrl(bad), bad).toBeNull()
  })
})

describe('загрузки', () => {
  const d = (patch: Partial<Download>): Download => ({
    id: '1', name: 'a.zip', host: 'a.example', received: 50, total: 100, speed: 10, state: 'running', ...patch,
  })

  test('состояние', () => {
    expect(statusText(d({}))).toBe('50 Б из 100 Б, осталось 5 с')
    expect(statusText(d({ total: null }))).toBe('50 Б')
    expect(statusText(d({ state: 'failed', error: 'disk' }))).toBe('На диске нет места')
  })

  test('сводка: при неизвестном размере доли нет', () => {
    expect(summarize([d({}), d({ received: 100, total: 300 }), d({ state: 'done' })])).toMatchObject({ running: 2, fraction: 0.375, attention: false })
    expect(summarize([d({}), d({ total: null })]).fraction).toBeNull()
    expect(summarize([d({ state: 'dangerous' })])).toMatchObject({ fraction: null, attention: true })
    expect(summarize([]).label).toBe('Загрузки')
  })

  test('расширение', () => {
    expect(['a.PDF', 'архив.tar.gz', 'без', 'a.download'].map(extension)).toEqual(['PDF', 'GZ', '', ''])
  })

  test('имя делится перед концом с расширением', () => {
    expect(splitName('длинный отчёт.pdf')).toEqual(['длинный о', 'тчёт.pdf'])
    expect(splitName('a.pdf')).toEqual(['', 'a.pdf'])
  })
})

test('разрешения: для уведомлений нет «только сейчас»', () => {
  expect(decisionsFor(['camera', 'microphone'])).toEqual(['deny', 'once', 'allow'])
  expect(decisionsFor(['notifications'])).toEqual(['deny', 'allow'])
  expect(requestText(['camera', 'microphone'])).toBe('просит камеру и микрофон')
})

test('подсказки: совпадения выделены, текст не меняется', () => {
  const hits = (text: string, query: string) => mark(text, query).filter((p) => p.hit).map((p) => p.text)
  expect(hits('Ёлки и ели', 'елки')).toEqual(['Ёлки'])
  expect(hits('Погода в Вологде', 'в')).toEqual(['в', 'В'])
  expect(hits('maps.example', 'exam')).toEqual(['exam'])
  expect(hits('a (b', '(b')).toEqual(['(b'])
  for (const text of ['Север и север', 'İstanbul', '']) expect(mark(text, 'сев i').map((p) => p.text).join('')).toBe(text)
})
