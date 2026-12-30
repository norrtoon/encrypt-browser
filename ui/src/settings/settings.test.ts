import { readFileSync } from 'node:fs'
import { describe, expect, test } from 'vitest'
import { DEFAULT_THEME } from '../theme/theme'
import { createBridge, type SettingsCommand } from './bridge'
import { engineHost, ERROR_TEXT, errorText, exampleUrl, validateEngine, validateTemplate } from './engineTemplate'
import { availableSections, searchSections } from './sections'
import { DEFAULTS, isDefault, type Features } from './types'

/** Исходники crate `search`: форма обязана отвечать так же, как ядро. */
const rust = (path: string) => readFileSync(new URL(`../../../crates/search/${path}`, import.meta.url), 'utf8')
const unquote = (s: string) => JSON.parse(`"${s}"`) as string

describe('шаблон поисковика', () => {
  const tests = rust('tests/engines.rs')

  test('ошибки — те же случаи, что в тестах crate search', () => {
    const cases = [...tests.matchAll(/\("((?:[^"\\]|\\.)*)",\s*E::(\w+)\)/g)].map((m) => [unquote(m[1]), m[2]])
    expect(cases.length).toBeGreaterThan(20)
    for (const [template, error] of cases) expect([template, validateEngine('Мой', template)]).toEqual([template, error])
    expect(new Set([...cases.map((c) => c[1]), 'EmptyName'])).toEqual(new Set(Object.keys(ERROR_TEXT)))
  })

  test('верные шаблоны из тестов crate search проходят', () => {
    const block = tests.slice(tests.indexOf('fn custom_engine_accepts'), tests.indexOf('fn custom_engine_rejects'))
    const good = [...block.matchAll(/\(\s*"((?:[^"\\]|\\.)*)",\s*"/g)].map((m) => unquote(m[1]))
    expect(good.length).toBeGreaterThan(6)
    for (const template of good) expect([template, validateEngine('Мой', template)]).toEqual([template, null])
  })

  test('тексты ошибок совпадают с ядром', () => {
    const display = rust('src/engines.rs').split('impl fmt::Display for TemplateError')[1].split('impl std::error')[0]
    const texts = Object.fromEntries(
      [...display.matchAll(/Self::(\w+) => \{?\s*"([^"]*)"/g)].map((m) => [m[1], m[2]]),
    )
    expect(texts).toEqual(ERROR_TEXT)
    expect(errorText('EmptyName')).toBe('Укажите название поисковика')
  })

  test('пустое название — раньше ошибок адреса', () => {
    expect(validateEngine('  ', '')).toBe('EmptyName')
    expect(validateTemplate('')).toBe('InvalidUrl')
  })

  test('пример показывает запрос как есть, $& — не подстановка', () => {
    expect(exampleUrl(' https://a.example/?q=%s ', "кот & $&'")).toBe("https://a.example/?q=кот & $&'")
    expect(engineHost('https://www.a.example/?q=%s')).toBe('a.example')
  })
})

describe('разделы и поиск', () => {
  const all: Features = { verticalTabs: true, transparency: true, customWallpaper: true, sitePermissions: true }
  const none: Features = { verticalTabs: false, transparency: false, customWallpaper: false, sitePermissions: false }
  const items = (query: string, features = all) =>
    searchSections(availableSections(features), query).flatMap((s) => s.items.map((i) => i.id))

  test('недоступное не показывается и не ищется, пустых разделов нет', () => {
    const now = availableSections(none)
    expect(now.map((s) => s.id)).toEqual(['search', 'appearance', 'newtab'])
    expect(now.every((s) => s.items.length > 0)).toBe(true)
    expect(items('вертикальные', none)).toEqual([])
    expect(items('прозрачность', none)).toEqual([])
    expect(items('вертикальные')).toEqual(['tabLayout'])
  })

  test('по началу слова, без учёта регистра и ё, все слова запроса', () => {
    expect(items('ТЁМНАЯ')).toContain('mode')
    expect(items('темн')).toContain('mode')
    expect(items('яндекс')).toEqual(['engine'])
    expect(items('новая обои')).toEqual(['wallpaper'])
    expect(items('обои яндекс')).toEqual([])
    expect(items('ема')).toEqual([])
  })

  test('сброс стоит последним во внешнем виде и находится по слову «сброс»', () => {
    for (const f of [all, none]) {
      expect(availableSections(f).find((s) => s.id === 'appearance')?.items.at(-1)?.id).toBe('reset')
      for (const q of ['сброс', 'Сбросить', 'сброс настроек']) expect(items(q, f)).toEqual(['reset'])
    }
  })

  test('название раздела находит всё в нём, пустой запрос — всё', () => {
    expect(items('внешний вид')).toEqual(['mode', 'palette', 'siteTint', 'transparency', 'reset'])
    expect(items('  ')).toHaveLength(12)
    expect(items('сетевые')).toEqual(['networkSuggestions'])
  })
})

describe('значения по умолчанию', () => {
  test('совпадают с темой', () => {
    for (const key of ['mode', 'palette', 'customAccent', 'siteTint', 'transparency'] as const) {
      expect(DEFAULTS[key]).toBe(DEFAULT_THEME[key])
    }
  })

  test('свои поисковики не мешают считать настройки начальными', () => {
    const own = { id: 'x', name: 'x', template: 'https://a.example/%s' }
    expect(isDefault({ ...DEFAULTS, customEngines: [own] })).toBe(true)
    expect(isDefault({ ...DEFAULTS, customEngines: [], engine: 'x' })).toBe(false)
  })
})

describe('мост к ядру', () => {
  test('уходят только изменённые настройки, которые хранит ядро', () => {
    const sent: SettingsCommand[] = []
    const { actions } = createBridge((command) => sent.push(command))
    actions.onchange({ palette: 'rose', customAccent: null })
    actions.onchange({ transparency: false })
    actions.onpreview({ customAccent: '#22c55e' })
    expect(sent).toEqual([
      { type: 'Change', patch: { palette: 'rose', customAccent: null } },
      { type: 'PreviewAccent', color: '#22c55e' },
    ])
  })

  test('ответы на сохранение поисковика не путаются', async () => {
    const { actions, receive } = createBridge(() => {})
    const draft = { id: null, name: 'A', template: 'https://a.example/?q=%s' }
    const [first, second] = [actions.onsaveengine(draft), actions.onsaveengine(draft)]
    receive({ type: 'EngineSaved', request: 2, error: 'ошибка' })
    receive({ type: 'EngineSaved', request: 1, error: null })
    expect(await Promise.all([first, second])).toEqual([null, 'ошибка'])
  })
})
