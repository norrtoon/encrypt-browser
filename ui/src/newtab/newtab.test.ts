import { describe, expect, test } from 'vitest'
import { contrast, parseHex } from '../theme/color'
import { AA, computeScheme, PALETTES, type ResolvedMode } from '../theme/palette'
import { destination, engineById, ENGINES, searchUrl } from './engines'
import { resolveInput } from './input'
import { defaultSettings, parseSettings, themeFromQuery } from './settings'
import { colorFromHost, DEFAULT_SITES, gridColumns, inkOn, letterOf, MAX_SITES, titleFromUrl } from './sites'
import { GRADIENT_SPOTS, gradientContrast, MIN_VEIL, statsFromPixels, veilAlpha } from './wallpaper'

const MODES: ResolvedMode[] = ['dark', 'light']

describe('разбор ввода: адрес или поиск', () => {
  const url = (text: string) => {
    const r = resolveInput(text)
    return r?.kind === 'url' ? r.url : null
  }
  const isSearch = (text: string) => resolveInput(text)?.kind === 'search'

  test('домены открываются по https', () => {
    expect(url('example.org')).toBe('https://example.org/')
    expect(url('ru.wikipedia.org/wiki/Браузер')).toBe('https://ru.wikipedia.org/wiki/%D0%91%D1%80%D0%B0%D1%83%D0%B7%D0%B5%D1%80')
    expect(url('sub.example.co.uk/path?q=1#top')).toBe('https://sub.example.co.uk/path?q=1#top')
    expect(url('кто.рф')).toBe('https://xn--j1ail.xn--p1ai/')
    expect(url('example.org.')).toBe('https://example.org./')
  })

  test('localhost, IP и порты', () => {
    expect(url('localhost')).toBe('https://localhost/')
    expect(url('localhost:5173')).toBe('https://localhost:5173/')
    expect(url('192.168.0.1:8080/admin')).toBe('https://192.168.0.1:8080/admin')
    expect(isSearch('localhost:99999')).toBe(true)
    expect(isSearch('999.1.1.1')).toBe(true)
  })

  test('адреса со схемой — как есть', () => {
    expect(url('https://example.org/a b'.replace(' ', '%20'))).toBe('https://example.org/a%20b')
    expect(url('http://example.org')).toBe('http://example.org/')
    expect(url('encrypt://settings/')).toBe('encrypt://settings/')
    expect(url('about:blank')).toBe('about:blank')
  })

  test('опасные и непонятные схемы — поиск, а не переход', () => {
    expect(isSearch('javascript:alert(1)')).toBe(true)
    expect(isSearch('data:text/html,<b>x</b>')).toBe(true)
    expect(isSearch('vbscript:x')).toBe(true)
  })

  test('обычные запросы', () => {
    expect(isSearch('погода')).toBe(true)
    expect(isSearch('как выбрать браузер')).toBe(true)
    expect(isSearch('example.org что это')).toBe(true)
    expect(isSearch('news')).toBe(true)
    expect(isSearch('3.14')).toBe(true)
    expect(isSearch('C++')).toBe(true)
    expect(resolveInput('   ')).toBeNull()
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
    expect(destination('github.com', ddg)).toBe('https://github.com/')
    expect(destination('github', ddg)).toBe('https://duckduckgo.com/?q=github')
    expect(destination('', ddg)).toBeNull()
  })

  test('неизвестный поисковик — по умолчанию', () => {
    expect(engineById('altavista').id).toBe('google')
  })
})

describe('настройки', () => {
  test('повреждённые данные — значения по умолчанию', () => {
    expect(parseSettings(null)).toEqual(defaultSettings())
    expect(parseSettings('{oops')).toEqual(defaultSettings())
    expect(parseSettings('42')).toEqual(defaultSettings())
  })

  test('сохраняются только корректные поля и сайты', () => {
    const s = parseSettings(
      JSON.stringify({
        engine: 'yandex',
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
    expect(s.engine).toBe('yandex')
    expect(s.showSites).toBe(false)
    expect(s.wallpaper).toBe('dusk')
    expect(s.sites[0].id).toBe('a')
    expect(s.sites.some((x) => x.id === 'b' || x.id === 'c')).toBe(false)
    expect(s.sites.length).toBe(MAX_SITES)
  })

  test('тема из адреса страницы', () => {
    expect(themeFromQuery('?palette=blue&mode=light')).toEqual({ palette: 'blue', mode: 'light' })
    expect(themeFromQuery('?accent=%2322c55e&power=saving')).toEqual({ customAccent: '#22c55e', powerSaving: true })
    expect(themeFromQuery('?palette=neon&mode=night&accent=red')).toEqual({})
  })
})

describe('сайты', () => {
  test('по умолчанию 4 сайта, обои «Сияние», Google', () => {
    expect(DEFAULT_SITES.map((s) => s.title)).toEqual(['YouTube', 'GitHub', 'Gmail', 'Reddit'])
    const d = parseSettings(null)
    expect(d.wallpaper).toBe('aurora')
    expect(d.engine).toBe('google')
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
