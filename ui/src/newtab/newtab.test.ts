import { describe, expect, test } from 'vitest'
import inputCases from '../../../crates/search/tests/input_cases.json'
import { contrast, parseHex } from '../theme/color'
import { themeFromQuery } from '../theme/query'
import { AA, computeScheme, PALETTES, type ResolvedMode } from '../theme/palette'
import { destination, engineById, engineChoices, engineFromQuery, ENGINES, searchUrl } from './engines'
import { resolveInput } from './input'
import { DEFAULT_VIEW, parseSettings, viewFromQuery, withView } from './settings'
import { colorFromHost, DEFAULT_SITES, gridColumns, inkOn, isDefaultSites, letterOf, MAX_SITES, titleFromUrl } from './sites'
import { GRADIENT_SPOTS, gradientContrast, MIN_VEIL, statsFromPixels, veilAlpha } from './wallpaper'

const MODES: ResolvedMode[] = ['dark', 'light']

describe('разбор ввода: адрес, поиск или отказ', () => {
  // Общий образец с адресной строкой (crates/search/tests/input.rs).
  test.each(inputCases)('$group: $input', ({ input, expect: expected }) => {
    const r = resolveInput(input)
    const actual =
      r === null
        ? null
        : r.kind === 'url'
          ? { url: r.url }
          : r.kind === 'search'
            ? { search: r.query }
            : { unsupported: true }
    expect(actual).toEqual(expected)
  })
})

describe('поисковики', () => {
  test('шаблоны: https, ровно один %s', () => {
    for (const e of ENGINES) {
      expect(e.template.startsWith('https://'), e.id).toBe(true)
      expect(e.template.split('%s').length - 1, e.id).toBe(1)
    }
  })

  test('адрес поиска для каждого поисковика', () => {
    const q = 'кот & пёс?'
    const enc = encodeURIComponent(q)
    expect(searchUrl(engineById('google'), q)).toBe(`https://www.google.com/search?q=${enc}`)
    expect(searchUrl(engineById('duckduckgo'), q)).toBe(`https://duckduckgo.com/?q=${enc}`)
    expect(searchUrl(engineById('bing'), q)).toBe(`https://www.bing.com/search?q=${enc}`)
    expect(searchUrl(engineById('yandex'), q)).toBe(`https://yandex.ru/search/?text=${enc}`)
    expect(searchUrl(engineById('brave'), q)).toBe(`https://search.brave.com/search?q=${enc}`)
    expect(searchUrl(engineById('startpage'), q)).toBe(`https://www.startpage.com/sp/search?query=${enc}`)
  })

  test('запрос не может вырваться из параметра', () => {
    const u = new URL(searchUrl(engineById('google'), 'a&q=evil#x'))
    expect(u.searchParams.getAll('q')).toEqual(['a&q=evil#x'])
    expect(u.hash).toBe('')
  })

  test('destination: адрес — переход, текст — поиск', () => {
    const ddg = engineById('duckduckgo')
    expect(destination('github.com', ddg)).toEqual({ kind: 'open', url: 'https://github.com/' })
    expect(destination('github', ddg)).toEqual({ kind: 'open', url: 'https://duckduckgo.com/?q=github' })
    expect(destination('', ddg)).toBeNull()
  })

  test('неподдерживаемый ввод не уходит поисковику', () => {
    const unsupported = inputCases.filter((c) => c.expect && 'unsupported' in c.expect)
    expect(unsupported.length).toBeGreaterThan(20)
    for (const c of unsupported)
      expect(destination(c.input, engineById('google')), c.input).toEqual({ kind: 'unsupported' })
  })

  test('поисковик браузера из адреса страницы', () => {
    expect(engineFromQuery('?engine=yandex').id).toBe('yandex')
    expect(engineFromQuery('').id).toBe('google')
    expect(engineFromQuery('?engine=altavista').id).toBe('google')
    const query = (name: string, template: string) =>
      `?${new URLSearchParams({ engine: 'custom', name, template })}`
    const custom = engineFromQuery(query('Свой', 'https://s.example/?q=%s'))
    expect(custom).toMatchObject({ id: 'custom', name: 'Свой', letter: 'С' })
    expect(searchUrl(custom, 'a&b $&')).toBe('https://s.example/?q=a%26b%20%24%26')
    expect(engineChoices(custom).at(-1)).toBe(custom)
    expect(engineFromQuery(query('Л', 'http://localhost:8080/?q=%s')).id).toBe('custom')
    for (const bad of [
      '',
      'https://s.example/',
      'https://%s.example/',
      'https://s.example/?q=%s&w=%s',
      'http://s.example/?q=%s',
      'http://127.evil.example/?q=%s',
      'http://localhost@evil.example/?q=%s',
      'https://u:p@s.example/?q=%s',
      'javascript:alert(%s)',
      'https:///%s/x',
      'https://s.example/ ?q=%s',
    ])
      expect(engineFromQuery(query('x', bad)).id, bad).toBe('google')
  })

  test('неизвестный поисковик — по умолчанию', () => {
    expect(engineById('altavista').id).toBe('google')
  })
})

describe('настройки', () => {
  test('повреждённые данные — значения по умолчанию', () => {
    const base = { sites: DEFAULT_SITES, view: null }
    for (const raw of [null, '{oops', '42', '{}']) expect(parseSettings(raw), String(raw)).toEqual(base)
  })

  test('сохраняются только корректные поля и сайты', () => {
    const s = parseSettings(
      JSON.stringify({
        showSites: false,
        wallpaper: 'dusk',
        sites: [
          { id: 'a', title: 'A', url: 'https://a.example/', color: null },
          { id: 'b', title: 'B', url: 'javascript:alert(1)', color: null },
          { id: 'c', title: 'C', url: 'https://c.example/', color: 'red' },
          ...Array.from({ length: 12 }, (_, i) => ({ id: `x${i}`, title: 'X', url: 'https://x.example/', color: '#123456' })),
        ],
      }),
    )
    expect(s.view).toEqual({ showSites: false, wallpaper: 'dusk' })
    expect(s.sites[0].id).toBe('a')
    expect(s.sites.some((x) => x.id === 'b' || x.id === 'c')).toBe(false)
    expect(s.sites.length).toBe(MAX_SITES)
  })

  test('вид из адреса страницы', () => {
    expect(viewFromQuery('?engine=bing&wallpaper=mist&sites=0')).toEqual({ wallpaper: 'mist', showSites: false })
    for (const bad of ['', '?wallpaper=mist', '?sites=1', '?wallpaper=neon&sites=1', '?wallpaper=mist&sites=yes'])
      expect(viewFromQuery(bad), bad).toBeNull()
  })

  test('прежний выбор страницы дописывается в адрес для ядра', () => {
    const view = { wallpaper: 'dusk', showSites: false } as const
    expect(withView('?engine=google&mode=dark', view)).toBe('?engine=google&mode=dark&wallpaper=dusk&sites=0')
    expect(viewFromQuery(withView('', view))).toEqual(view)
  })

  test('тема из адреса страницы', () => {
    expect(themeFromQuery('?palette=blue&mode=light')).toEqual({ palette: 'blue', mode: 'light' })
    expect(themeFromQuery('?accent=%2322c55e&power=saving')).toEqual({ customAccent: '#22c55e', powerSaving: true })
    expect(themeFromQuery('?mode=system&tint=0')).toEqual({ mode: 'system', siteTint: false })
    expect(themeFromQuery('?palette=neon&mode=night&accent=red&tint=x')).toEqual({})
  })
})

describe('сайты', () => {
  test('по умолчанию 4 сайта, обои «Сияние»', () => {
    expect(DEFAULT_SITES.map((s) => s.title)).toEqual(['YouTube', 'GitHub', 'Gmail', 'Reddit'])
    expect(DEFAULT_VIEW).toEqual({ wallpaper: 'aurora', showSites: true })
  })

  test('начальный набор узнаётся по названиям, адресам и порядку', () => {
    const copy = DEFAULT_SITES.map((s) => ({ ...s, id: 'другой' }))
    expect(isDefaultSites(copy)).toBe(true)
    expect(isDefaultSites(copy.toReversed())).toBe(false)
    expect(isDefaultSites(copy.slice(1))).toBe(false)
    expect(isDefaultSites([{ ...copy[0], title: 'Видео' }, ...copy.slice(1)])).toBe(false)
  })

  test('сетка: один ряд до 5 плиток, дальше два ровных ряда', () => {
    expect([1, 4, 5, 6, 7, 8].map(gridColumns)).toEqual([1, 4, 5, 3, 4, 4])
  })

  test('набор по умолчанию: не больше 8, https', () => {
    expect(DEFAULT_SITES.length).toBeLessThanOrEqual(MAX_SITES)
    for (const s of DEFAULT_SITES) expect(resolveInput(s.url)).toEqual({ kind: 'url', url: s.url })
  })

  test('название и буква', () => {
    expect(titleFromUrl('https://www.kitchen-stories.ru/x')).toBe('Kitchen-stories')
    expect(letterOf({ title: '  «Хабр»', url: '' })).toBe('Х')
    expect(letterOf({ title: '', url: 'https://github.com/' })).toBe('G')
  })

  test('буква на плитке читается (≥ 3:1 — крупный текст)', () => {
    const colors = [...DEFAULT_SITES.map((s) => s.color!), ...['a.ru', 'b.com', 'mail.example', 'zz.top'].map(colorFromHost)]
    for (const c of colors) expect(contrast(parseHex(c), parseHex(inkOn(c))), c).toBeGreaterThanOrEqual(3)
  })
})

describe('обои', () => {
  for (const p of PALETTES) {
    for (const mode of MODES) {
      test(`градиенты, ${p.name}, ${mode}: текст держит AA`, () => {
        const s = computeScheme(p, mode)
        for (const id of Object.keys(GRADIENT_SPOTS) as (keyof typeof GRADIENT_SPOTS)[]) {
          const c = gradientContrast(s, id)
          expect(c.secondary, `${id}: вторичный`).toBeGreaterThanOrEqual(AA)
          expect(c.text, `${id}: основной`).toBeGreaterThanOrEqual(AA)
        }
      })
    }
  }

  test('вуаль своей картинки: текст держит AA на самых светлых и тёмных местах', () => {
    const white = { r: 1, g: 1, b: 1 }
    const black = { r: 0, g: 0, b: 0 }
    const mid = { r: 0.5, g: 0.45, b: 0.4 }
    for (const mode of MODES) {
      const s = computeScheme(PALETTES[0], mode)
      for (const stats of [{ darkest: black, lightest: white }, { darkest: mid, lightest: mid }, { darkest: black, lightest: black }]) {
        const a = veilAlpha(stats, s)
        expect(a).toBeGreaterThanOrEqual(MIN_VEIL)
        for (const c of [stats.darkest, stats.lightest]) {
          const under = {
            r: s.neutrals.bg.r * a + c.r * (1 - a),
            g: s.neutrals.bg.g * a + c.g * (1 - a),
            b: s.neutrals.bg.b * a + c.b * (1 - a),
          }
          expect(contrast(s.neutrals.textSecondary, under)).toBeGreaterThanOrEqual(AA)
        }
      }
    }
  })

  test('крайние цвета картинки по пикселям', () => {
    const data = new Uint8ClampedArray(100 * 4)
    for (let i = 0; i < 100; i++) data.set(i < 50 ? [0, 0, 0, 255] : [255, 255, 255, 255], i * 4)
    const st = statsFromPixels(data)
    expect(st.darkest).toEqual({ r: 0, g: 0, b: 0 })
    expect(st.lightest).toEqual({ r: 1, g: 1, b: 1 })
  })
})
