/// <reference types="node" />
import { readFileSync } from 'node:fs'
import { describe, expect, test } from 'vitest'
import backgrounds from '../../../crates/core/tests/theme_backgrounds.json'
import { contrast, hueDistance, oklchToRgb, parseHex, rgbToOklch, toHex } from './color'
import {
  AI_MIN_HUE_DISTANCE,
  auditScheme,
  computeScheme,
  PALETTES,
  schemeToTokens,
  type ResolvedMode,
} from './palette'
import { themeFromQuery } from './query'
import { DEFAULT_THEME, tokensFor, type ThemeSettings } from './theme'

const MODES: ResolvedMode[] = ['dark', 'light']
const FLAGS = { transparency: true, powerSaving: false }

describe('цветовая математика', () => {
  test('hex → OKLCH → hex без потерь', () => {
    for (const hex of ['#000000', '#ffffff', '#8b5cf6', '#10b981', '#f59e0b', '#808080', '#123456']) {
      expect(toHex(oklchToRgb(rgbToOklch(parseHex(hex))))).toBe(hex)
    }
  })

  test('известные значения OKLCH', () => {
    const violet = rgbToOklch(parseHex('#8b5cf6'))
    expect(violet.l).toBeCloseTo(0.606, 2)
    expect(violet.h).toBeCloseTo(292.7, 0)
  })

  test('цвет вне гамута приводится к sRGB уменьшением хромы', () => {
    const rgb = oklchToRgb({ l: 0.7, c: 0.4, h: 150 })
    for (const v of [rgb.r, rgb.g, rgb.b]) expect(v).toBeGreaterThanOrEqual(0)
    for (const v of [rgb.r, rgb.g, rgb.b]) expect(v).toBeLessThanOrEqual(1)
    expect(rgbToOklch(rgb).h).toBeCloseTo(150, -1)
  })

  test('контраст по WCAG', () => {
    expect(contrast(parseHex('#000'), parseHex('#fff'))).toBeCloseTo(21, 5)
    expect(contrast(parseHex('#777'), parseHex('#fff'))).toBeCloseTo(4.48, 2)
  })

  test('расстояние между тонами', () => {
    expect(hueDistance(350, 10)).toBe(20)
    expect(hueDistance(0, 180)).toBe(180)
  })
})

const failures = (accent: string, mode: ResolvedMode, accent2?: string) =>
  auditScheme(computeScheme({ accent, accent2 }, mode))
    .filter((c) => !c.pass)
    .map((c) => `${accent} ${mode}: ${c.pair} = ${c.ratio.toFixed(2)} < ${c.min}`)

describe('готовые палитры', () => {
  for (const p of PALETTES) {
    for (const mode of MODES) {
      test(`${p.name}, ${mode}: все пары держат контраст`, () => {
        expect(failures(p.accent, mode, p.accent2)).toEqual([])
      })
    }
  }

  test('фиолетовая палитра: заливка ровно #8B5CF6 с белым текстом в обоих режимах', () => {
    for (const mode of MODES) {
      const t = tokensFor({ ...DEFAULT_THEME, palette: 'violet' }, mode)
      expect(t['--accent']).toBe('#8b5cf6')
      expect(t['--on-accent']).toBe('#ffffff')
    }
  })

  test('точный цвет — только у фиолетовой палитры, остальные подгоняются под AA', () => {
    expect(PALETTES.filter((p) => p.exactAccent).map((p) => p.id)).toEqual(['violet'])
    expect(computeScheme({ accent: '#8b5cf6' }, 'dark').accent.fill).not.toEqual(parseHex('#8b5cf6'))
  })
})

/** Сетка своих акцентов: 36 тонов × 5 светлот × 4 хромы = 720 цветов. */
const customAccents = (() => {
  const out: string[] = []
  for (let h = 0; h < 360; h += 10)
    for (const l of [0.25, 0.45, 0.65, 0.8, 0.95])
      for (const c of [0.01, 0.08, 0.16, 0.3]) out.push(toHex(oklchToRgb({ l, c, h })))
  return [...new Set(out)]
})()

describe('свой акцент', () => {
  test('все производные цвета держат контраст в обоих режимах', () => {
    const all = customAccents.flatMap((hex) => MODES.flatMap((m) => failures(hex, m)))
    expect(all).toEqual([])
  })

  test('крайние цвета: белый, чёрный, серый', () => {
    for (const hex of ['#ffffff', '#000000', '#808080', '#ff0000', '#00ff00', '#0000ff', '#ffff00'])
      for (const mode of MODES) expect(failures(hex, mode)).toEqual([])
  })

  test('цвет ИИ всегда далеко от акцента по тону', () => {
    for (const hex of customAccents) {
      const accent = rgbToOklch(parseHex(hex))
      if (accent.c < 0.04) continue // серый акцент: тон не важен
      const ai = rgbToOklch(computeScheme({ accent: hex }, 'dark').ai.fill)
      expect(hueDistance(ai.h, accent.h), hex).toBeGreaterThanOrEqual(AI_MIN_HUE_DISTANCE - 5)
    }
  })
})

describe('приватное окно', () => {
  const PRIVATE: ThemeSettings = { ...DEFAULT_THEME, privateWindow: true }

  test('держит контраст во всех палитрах и на своих акцентах', () => {
    const inputs = [...PALETTES, ...customAccents.map((accent) => ({ accent }))]
    const bad = inputs.flatMap((p) =>
      auditScheme(computeScheme({ ...p, privateWindow: true }, 'dark'))
        .filter((c) => !c.pass)
        .map((c) => `${p.accent} ${c.pair} ${c.ratio}`),
    )
    expect(bad).toEqual([])
  })

  test('одинаково в светлой и тёмной теме, панель непрозрачная', () => {
    expect(tokensFor(PRIVATE, 'light')).toEqual(tokensFor(PRIVATE, 'dark'))
    expect(tokensFor(PRIVATE, 'dark')['--panel']).toBe(tokensFor(PRIVATE, 'dark')['--surface'])
  })

  test('насыщенность панели далека от обычной, даже у серого акцента', () => {
    for (const s of [...PALETTES.map((p) => ({ palette: p.id })), { customAccent: '#808080' }]) {
      const surface = (privateWindow: boolean) =>
        rgbToOklch(parseHex(tokensFor({ ...DEFAULT_THEME, ...s, transparency: false, privateWindow }, 'dark')['--surface'])).c
      expect(surface(true) - surface(false)).toBeGreaterThan(0.03)
    }
  })

  test('приходит в адресе', () => {
    expect(themeFromQuery('?mode=light&private=1').privateWindow).toBe(true)
    expect(themeFromQuery('?mode=light').privateWindow).toBeUndefined()
  })
})

describe('токены', () => {
  test('у всех палитр и режимов одинаковый набор переменных', () => {
    const keys = (accent: string, mode: ResolvedMode) =>
      Object.keys(schemeToTokens(computeScheme({ accent }, mode), FLAGS)).sort()
    const reference = keys(PALETTES[0].accent, 'dark')
    for (const p of PALETTES) for (const m of MODES) expect(keys(p.accent, m)).toEqual(reference)
    for (const name of ['--bg', '--text', '--accent', '--on-accent', '--accent-glow', '--ai', '--ai-glow', '--danger'])
      expect(reference).toContain(name)
  })

  test('режим экономии отключает свечение и прозрачность', () => {
    const t = tokensFor({ ...DEFAULT_THEME, powerSaving: true }, 'dark')
    expect(t['--accent-glow']).toBe('none')
    expect(t['--ai-glow']).toBe('none')
    expect(t['--panel']).toBe(t['--surface'])
  })

  test('без прозрачности панель непрозрачная', () => {
    const t = tokensFor({ ...DEFAULT_THEME, transparency: false }, 'light')
    expect(t['--panel']).toBe(t['--surface'])
  })

  test('запасные цвета в theme.css совпадают с расчётом по умолчанию', () => {
    const css = readFileSync(new URL('./theme.css', import.meta.url), 'utf8')
    const t = tokensFor(DEFAULT_THEME, 'dark')
    for (const name of ['--bg', '--text'] as const) {
      expect(css).toContain(`${name}: ${t[name]};`)
    }
  })
})

describe('фон, который ядро рисует до загрузки страниц', () => {
  // Общий образец с crates/core/src/theme.rs.
  test.each(backgrounds)('$palette $accent', ({ palette, accent, dark, light }) => {
    const theme = { ...DEFAULT_THEME, palette, customAccent: accent } as ThemeSettings
    expect(tokensFor(theme, 'dark')['--bg']).toBe(dark)
    expect(tokensFor(theme, 'light')['--bg']).toBe(light)
  })

  test('в образце все палитры', () => {
    for (const p of PALETTES) expect(backgrounds.some((b) => b.palette === p.id && !b.accent), p.id).toBe(true)
  })
})
