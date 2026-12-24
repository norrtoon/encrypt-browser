/**
 * Палитры Encrypt и расчёт всех цветовых токенов из одного акцентного цвета.
 *
 * Все цвета (готовые палитры и свой акцент) считаются одной функцией, поэтому
 * гарантии контраста одинаковы для всех: каждая пара «текст / фон» держит WCAG AA
 * (4.5:1), а основной текст — AAA (7:1). Проверка — auditScheme(); юнит-тесты
 * прогоняют её для всех палитр и сетки своих цветов.
 */
import {
  composite,
  contrast,
  hueDistance,
  oklchToRgb,
  parseHex,
  rgba,
  rgbToOklch,
  toHex,
  type Oklch,
  type Rgb,
} from './color'

export type ResolvedMode = 'dark' | 'light'
export type PaletteId = 'violet' | 'emerald' | 'blue' | 'amber' | 'rose'

export interface PalettePreset {
  id: PaletteId
  name: string
  /** Основной акцент. */
  accent: string
  /** Второй цвет градиента акцента. */
  accent2: string
  /**
   * Заливка — ровно этот цвет, без подгонки под контраст (решение пользователя для
   * фирменного #8B5CF6: белый текст на нём 4.23:1 вместо 4.5:1). Hover, active и
   * цвет акцента для текста по-прежнему держат AA.
   */
  exactAccent?: boolean
}

export const PALETTES: readonly PalettePreset[] = [
  { id: 'violet', name: 'Фиолетовая', accent: '#8b5cf6', accent2: '#6366f1', exactAccent: true },
  { id: 'emerald', name: 'Изумрудная', accent: '#10b981', accent2: '#14b8a6' },
  { id: 'blue', name: 'Синяя', accent: '#3b82f6', accent2: '#0ea5e9' },
  { id: 'amber', name: 'Янтарная', accent: '#f59e0b', accent2: '#f97316' },
  { id: 'rose', name: 'Розовая', accent: '#f43f5e', accent2: '#ec4899' },
]

export const DEFAULT_PALETTE: PaletteId = 'violet'

/** WCAG AA для обычного текста. */
export const AA = 4.5
/** WCAG AAA: для основного текста. */
export const AAA = 7
/**
 * Нижняя граница для точного фирменного цвета (exactAccent): исключение из AA,
 * принятое пользователем. Порог защищает от того, чтобы оно незаметно ухудшилось.
 */
export const EXACT_ACCENT_MIN = 4.2

/** Для своего акцента второй цвет градиента — тот же цвет со сдвигом тона. */
const ACCENT2_HUE_SHIFT = -18

/**
 * Кандидаты цвета ИИ по порядку предпочтения: бирюзовый, затем фуксия.
 * Берётся первый, чей тон отстоит от акцента не меньше чем на AI_MIN_HUE_DISTANCE.
 * Кандидаты отстоят друг от друга на 130°, поэтому хотя бы один подходит всегда.
 */
export const AI_CANDIDATES: readonly { name: string; seed: Oklch }[] = [
  { name: 'бирюзовый', seed: { l: 0.8, c: 0.13, h: 205 } },
  { name: 'фуксия', seed: { l: 0.68, c: 0.22, h: 335 } },
]
export const AI_MIN_HUE_DISTANCE = 60
/** Ниже этой хромы акцент почти серый, и его тон ничего не значит. */
const ACHROMATIC = 0.04
const BRAND_HUE = 293

const STATUS_SEEDS = {
  success: { l: 0.7, c: 0.17, h: 150 },
  warning: { l: 0.8, c: 0.16, h: 75 },
  danger: { l: 0.63, c: 0.22, h: 25 },
} satisfies Record<string, Oklch>

const WHITE: Rgb = { r: 1, g: 1, b: 1 }

/* ------------------------------------------------------------------ */
/* Подбор светлоты под контраст                                         */
/* ------------------------------------------------------------------ */

const minContrast = (c: Rgb, against: readonly Rgb[]) => Math.min(...against.map((a) => contrast(c, a)))

/**
 * Сдвигает светлоту цвета в направлении dir (+1 светлее, −1 темнее) ровно настолько,
 * чтобы контраст со всеми фонами из against был не ниже target. Тон и хрома
 * сохраняются (хрома уменьшается, только если цвет выходит из гамута).
 */
function solveLightness(start: Oklch, against: readonly Rgb[], target: number, dir: 1 | -1): Oklch {
  const passes = (l: number) => minContrast(oklchToRgb({ ...start, l }), against) >= target
  if (passes(start.l)) return start
  const end = dir > 0 ? 1 : 0
  if (!passes(end)) return { ...start, l: end }
  let fail = start.l
  let ok = end
  for (let i = 0; i < 24; i++) {
    const mid = (fail + ok) / 2
    if (passes(mid)) ok = mid
    else fail = mid
  }
  return { ...start, l: ok }
}

/* ------------------------------------------------------------------ */
/* Нейтральные цвета (графит / светлый)                                 */
/* ------------------------------------------------------------------ */

export interface Neutrals {
  bg: Rgb
  surface: Rgb
  raised: Rgb
  overlay: Rgb
  border: Rgb
  borderStrong: Rgb
  text: Rgb
  textSecondary: Rgb
  textMuted: Rgb
  /** Цвет, которым затемняют/высветляют фон при наведении (накладывается с альфой). */
  stateLayer: Rgb
  shadow: Rgb
}

/**
 * Приватное окно: тёмное в любой теме, а нейтральные цвета заметно окрашены тоном акцента.
 * Обычное окно таким не бывает, даже когда панель окрашена под сайт.
 */
const PRIVATE_SURFACES = {
  bg: { l: 0.2, c: 0.035 },
  surface: { l: 0.3, c: 0.085 },
  raised: { l: 0.39, c: 0.095 },
  overlay: { l: 0.34, c: 0.08 },
}

function privateNeutrals(hue: number): Neutrals {
  const n = (l: number, c: number): Rgb => oklchToRgb({ l, c, h: hue })
  const at = (key: keyof typeof PRIVATE_SURFACES) => n(PRIVATE_SURFACES[key].l, PRIVATE_SURFACES[key].c)
  const surfaces = { bg: at('bg'), surface: at('surface'), raised: at('raised'), overlay: at('overlay') }
  const all = Object.values(surfaces)
  const text = (l: number, target: number) => oklchToRgb(solveLightness({ l, c: 0.02, h: hue }, all, target, 1))
  return {
    ...surfaces,
    border: n(0.46, 0.08),
    borderStrong: n(0.56, 0.08),
    text: text(0.96, AAA),
    textSecondary: text(0.5, AAA),
    textMuted: text(0.4, AA),
    stateLayer: WHITE,
    shadow: n(0.06, 0.02),
  }
}

function neutrals(mode: ResolvedMode, hue: number): Neutrals {
  // Лёгкий оттенок акцента в нейтральных цветах, чтобы графит не был «мёртвым».
  const tint = mode === 'dark' ? 0.009 : 0.005
  const n = (l: number, c = tint): Rgb => oklchToRgb({ l, c, h: hue })

  if (mode === 'dark') {
    // Графит, не чёрный: окно ≈ #17171b, панели и поднятые поверхности светлее.
    const surfaces = { bg: n(0.21), surface: n(0.24), raised: n(0.28), overlay: n(0.31) }
    const all = Object.values(surfaces)
    return {
      ...surfaces,
      border: n(0.36),
      borderStrong: n(0.45),
      text: oklchToRgb(solveLightness({ l: 0.95, c: 0.004, h: hue }, all, AAA, 1)),
      textSecondary: oklchToRgb(solveLightness({ l: 0.5, c: 0.012, h: hue }, all, AAA, 1)),
      textMuted: oklchToRgb(solveLightness({ l: 0.4, c: 0.015, h: hue }, all, AA, 1)),
      stateLayer: WHITE,
      shadow: n(0.06, 0.01),
    }
  }

  const surfaces = { bg: n(0.965), surface: n(0.985), raised: WHITE, overlay: WHITE }
  const all = Object.values(surfaces)
  return {
    ...surfaces,
    border: n(0.885),
    borderStrong: n(0.8),
    text: oklchToRgb(solveLightness({ l: 0.22, c: 0.01, h: hue }, all, AAA, -1)),
    textSecondary: oklchToRgb(solveLightness({ l: 0.7, c: 0.015, h: hue }, all, AAA, -1)),
    textMuted: oklchToRgb(solveLightness({ l: 0.8, c: 0.018, h: hue }, all, AA, -1)),
    stateLayer: n(0.2, 0.02),
    shadow: n(0.25, 0.02),
  }
}

/* ------------------------------------------------------------------ */
/* Цветовая роль: акцент, ИИ, статусы                                   */
/* ------------------------------------------------------------------ */

export interface Role {
  /** Заливка (кнопка, бейдж), на ней пишут цветом `on`. */
  fill: Rgb
  hover: Rgb
  active: Rgb
  /** Цвет текста и иконок поверх заливки. */
  on: Rgb
  /** Цвет роли для текста, ссылок, иконок и колец фокуса на поверхностях темы. */
  text: Rgb
  softAlpha: number
  softHoverAlpha: number
  /** Заливка взята без подгонки под контраст (см. PalettePreset.exactAccent). */
  exact: boolean
}

const SOFT_ALPHA = { dark: 0.18, light: 0.12 }
const SOFT_HOVER_ALPHA = { dark: 0.26, light: 0.18 }
/** Насколько можно затемнить заливку ради белого текста, прежде чем предпочесть тёмный. */
const MAX_WHITE_SHIFT = 0.1

function deriveRole(seed: Oklch, n: Neutrals, mode: ResolvedMode, exact = false): Role {
  // Слишком светлую или тёмную заливку не отличить от фона: держим её в среднем диапазоне.
  const base: Oklch = { ...seed, l: Math.min(0.86, Math.max(0.4, seed.l)) }
  const ink = oklchToRgb({ l: 0.2, c: Math.min(0.04, seed.c), h: seed.h })

  // Белый текст предпочтителен; тёмный берём, если ради белого заливку пришлось бы сильно затемнить.
  const forWhite = solveLightness(base, [WHITE], AA, -1)
  const forInk = solveLightness(base, [ink], AA, 1)
  const whiteShift = base.l - forWhite.l
  // Для точного цвета белый текст сохраняется, пока держит порог исключения.
  const useWhite = exact
    ? contrast(oklchToRgb(seed), WHITE) >= Math.min(EXACT_ACCENT_MIN, contrast(oklchToRgb(seed), ink))
    : whiteShift <= MAX_WHITE_SHIFT || whiteShift <= forInk.l - base.l
  const fillLch = exact ? seed : useWhite ? forWhite : forInk
  const on = useWhite ? WHITE : ink
  // Наведение и нажатие уводят заливку от цвета текста, так что контраст только растёт.
  const away = useWhite ? -1 : 1
  const shifted = (dl: number) => oklchToRgb(solveLightness({ ...fillLch, l: fillLch.l + away * dl }, [on], AA, away))
  const fill = oklchToRgb(fillLch)

  const softAlpha = SOFT_ALPHA[mode]
  const softHoverAlpha = SOFT_HOVER_ALPHA[mode]
  const surfaces = [n.bg, n.surface, n.raised, n.overlay]
  // Цвет роли как текст должен читаться и на поверхностях, и на своей мягкой подложке.
  const backgrounds = [
    ...surfaces,
    ...surfaces.map((s) => composite(fill, softAlpha, s)),
    ...surfaces.map((s) => composite(fill, softHoverAlpha, s)),
  ]
  const text = oklchToRgb(solveLightness(base, backgrounds, AA, mode === 'dark' ? 1 : -1))

  return { fill, hover: shifted(0.04), active: shifted(0.08), on, text, softAlpha, softHoverAlpha, exact }
}

/* ------------------------------------------------------------------ */
/* Схема: все цвета одной темы                                          */
/* ------------------------------------------------------------------ */

export interface SchemeInput {
  accent: string
  /** Второй цвет градиента. Если не задан, рассчитывается из акцента. */
  accent2?: string
  /** Заливка акцента — ровно accent, без подгонки под контраст. */
  exactAccent?: boolean
  /** Приватное окно: всегда тёмная схема своих тонов. */
  privateWindow?: boolean
}

export interface Scheme {
  mode: ResolvedMode
  neutrals: Neutrals
  accent: Role
  /** Второй цвет градиента акцента, с тем же цветом текста, что у акцента. */
  accent2: Rgb
  ai: Role
  /** Какой кандидат выбран для ИИ и был ли сдвиг от основного. */
  aiChoice: { name: string; shifted: boolean }
  success: Role
  warning: Role
  danger: Role
}

export function chooseAiSeed(accent: Oklch): { name: string; seed: Oklch; shifted: boolean } {
  const [first] = AI_CANDIDATES
  if (accent.c < ACHROMATIC) return { ...first, shifted: false }
  const ok = AI_CANDIDATES.find((c) => hueDistance(c.seed.h, accent.h) >= AI_MIN_HUE_DISTANCE)
  const pick =
    ok ??
    AI_CANDIDATES.reduce((best, c) =>
      hueDistance(c.seed.h, accent.h) > hueDistance(best.seed.h, accent.h) ? c : best,
    )
  return { ...pick, shifted: pick !== first }
}

export function computeScheme(input: SchemeInput, wanted: ResolvedMode): Scheme {
  const mode = input.privateWindow ? 'dark' : wanted
  const accentLch = rgbToOklch(parseHex(input.accent))
  // У серого акцента тона нет: приватное окно берёт фирменный.
  const privateHue = accentLch.c < ACHROMATIC ? BRAND_HUE : accentLch.h
  const n = input.privateWindow ? privateNeutrals(privateHue) : neutrals(mode, accentLch.h)
  const accent = deriveRole(accentLch, n, mode, input.exactAccent ?? false)

  const accent2Seed = input.accent2
    ? rgbToOklch(parseHex(input.accent2))
    : { ...accentLch, h: (accentLch.h + ACCENT2_HUE_SHIFT + 360) % 360 }
  // Текст на градиенте один (accent.on), поэтому второй цвет подгоняем под него.
  const accent2 = oklchToRgb(
    solveLightness(accent2Seed, [accent.on], AA, accent.on === WHITE ? -1 : 1),
  )

  const ai = chooseAiSeed(accentLch)
  return {
    mode,
    neutrals: n,
    accent,
    accent2,
    ai: deriveRole(ai.seed, n, mode),
    aiChoice: { name: ai.name, shifted: ai.shifted },
    success: deriveRole(STATUS_SEEDS.success, n, mode),
    warning: deriveRole(STATUS_SEEDS.warning, n, mode),
    danger: deriveRole(STATUS_SEEDS.danger, n, mode),
  }
}

/* ------------------------------------------------------------------ */
/* Токены                                                               */
/* ------------------------------------------------------------------ */

export interface TokenFlags {
  /** Панели полупрозрачные, чтобы под ними работала системная vibrancy. */
  transparency: boolean
  /** Режим экономии: без свечения и прозрачности. */
  powerSaving: boolean
}

export type Tokens = Record<`--${string}`, string>

function roleTokens(name: string, r: Role, glow: string | null): Tokens {
  return {
    [`--${name}`]: toHex(r.fill),
    [`--${name}-hover`]: toHex(r.hover),
    [`--${name}-active`]: toHex(r.active),
    [`--on-${name}`]: toHex(r.on),
    [`--${name}-text`]: toHex(r.text),
    [`--${name}-soft`]: rgba(r.fill, r.softAlpha),
    [`--${name}-soft-hover`]: rgba(r.fill, r.softHoverAlpha),
    [`--${name}-border`]: rgba(r.text, 0.5),
    ...(glow === null ? {} : { [`--${name}-glow`]: glow }),
  }
}

function glow(r: Role, mode: ResolvedMode, flags: TokenFlags): string {
  if (flags.powerSaving) return 'none'
  const [ring, blur] = mode === 'dark' ? [0.45, 0.35] : [0.35, 0.22]
  return `0 0 0 1px ${rgba(r.fill, ring)}, 0 0 18px ${rgba(r.fill, blur)}`
}

/** Все цветовые токены схемы. Нецветовые токены (отступы, радиусы, шрифты, длительности) — в theme.css. */
export function schemeToTokens(s: Scheme, flags: TokenFlags): Tokens {
  const n = s.neutrals
  const dark = s.mode === 'dark'
  const glass = flags.transparency && !flags.powerSaving
  const shadow = (y: number, blur: number, a: number) => `0 ${y}px ${blur}px ${rgba(n.shadow, a)}`
  const k = dark ? 1 : 0.45

  return {
    '--bg': toHex(n.bg),
    '--surface': toHex(n.surface),
    '--surface-raised': toHex(n.raised),
    '--surface-overlay': toHex(n.overlay),
    '--panel': glass ? rgba(n.surface, dark ? 0.72 : 0.78) : toHex(n.surface),
    '--fill-hover': rgba(n.stateLayer, dark ? 0.06 : 0.05),
    '--fill-active': rgba(n.stateLayer, dark ? 0.1 : 0.09),
    '--border': toHex(n.border),
    '--border-strong': toHex(n.borderStrong),
    '--text': toHex(n.text),
    '--text-secondary': toHex(n.textSecondary),
    '--text-muted': toHex(n.textMuted),
    '--scrim': rgba(n.shadow, dark ? 0.55 : 0.3),
    '--shadow-sm': shadow(1, 2, 0.3 * k),
    '--shadow': `${shadow(4, 12, 0.35 * k)}, ${shadow(1, 3, 0.25 * k)}`,
    '--shadow-lg': `${shadow(16, 40, 0.5 * k)}, ${shadow(2, 8, 0.3 * k)}`,

    ...roleTokens('accent', s.accent, glow(s.accent, s.mode, flags)),
    '--accent-2': toHex(s.accent2),
    '--accent-gradient': `linear-gradient(135deg, ${toHex(s.accent.fill)}, ${toHex(s.accent2)})`,
    '--focus-ring': toHex(s.accent.text),
    '--selection': rgba(s.accent.fill, dark ? 0.35 : 0.25),

    ...roleTokens('ai', s.ai, glow(s.ai, s.mode, flags)),
    ...roleTokens('success', s.success, null),
    ...roleTokens('warning', s.warning, null),
    ...roleTokens('danger', s.danger, null),
  }
}

/* ------------------------------------------------------------------ */
/* Проверка контраста                                                   */
/* ------------------------------------------------------------------ */

export interface ContrastCheck {
  pair: string
  ratio: number
  min: number
  pass: boolean
}

/** Все пары «текст / фон», для которых система обещает контраст. Минимум по всем фонам пары. */
export function auditScheme(s: Scheme): ContrastCheck[] {
  const n = s.neutrals
  const surfaces = { bg: n.bg, surface: n.surface, raised: n.raised, overlay: n.overlay }
  const checks: ContrastCheck[] = []
  const check = (pair: string, fg: Rgb, bgs: readonly Rgb[], min: number) => {
    const ratio = minContrast(fg, bgs)
    checks.push({ pair, ratio, min, pass: ratio >= min })
  }
  const all = Object.values(surfaces)

  check('text / поверхности', n.text, all, AAA)
  check('text-secondary / поверхности', n.textSecondary, all, AAA)
  check('text-muted / поверхности', n.textMuted, all, AA)

  const roles = { accent: s.accent, ai: s.ai, success: s.success, warning: s.warning, danger: s.danger }
  for (const [name, r] of Object.entries(roles)) {
    if (r.exact) {
      check(`on-${name} / ${name} (точный фирменный цвет, исключение)`, r.on, [r.fill], EXACT_ACCENT_MIN)
      check(`on-${name} / ${name}-hover, active`, r.on, [r.hover, r.active], AA)
    } else {
      check(`on-${name} / ${name}, hover, active`, r.on, [r.fill, r.hover, r.active], AA)
    }
    const soft = all.flatMap((b) => [composite(r.fill, r.softAlpha, b), composite(r.fill, r.softHoverAlpha, b)])
    check(`${name}-text / поверхности и ${name}-soft`, r.text, [...all, ...soft], AA)
  }
  check('on-accent / accent-2 (градиент)', s.accent.on, [s.accent2], AA)
  return checks
}
