/**
 * API темы Encrypt. Остальной UI работает только с ним:
 *
 *   initTheme({ palette: 'violet', mode: 'system' })
 *   setTheme({ customAccent: '#22c55e' })
 *
 * Модуль считает цветовые токены (palette.ts) и выставляет их на :root как
 * CSS-переменные. Смена палитры или режима — только замена переменных, без
 * перезагрузки. В покое модуль ничего не делает: ни таймеров, ни опроса,
 * только подписка на prefers-color-scheme в режиме «как в системе».
 */
import { isHex } from './color'
import {
  computeScheme,
  DEFAULT_PALETTE,
  PALETTES,
  schemeToTokens,
  type PaletteId,
  type ResolvedMode,
  type Scheme,
  type SchemeInput,
  type Tokens,
} from './palette'

export type ThemeMode = 'dark' | 'light' | 'system'

export interface ThemeSettings {
  palette: PaletteId
  /** Свой акцент (#rrggbb). Если задан, перекрывает палитру. */
  customAccent: string | null
  mode: ThemeMode
  /** Полупрозрачные панели под системную vibrancy. Пока только переменная и класс. */
  transparency: boolean
  /** Окраска панели под сайт. Пока только класс и переменная --site-tint, без логики. */
  siteTint: boolean
  /** Режим экономии: без свечения и прозрачности. Включает ядро (батарея, «Энергосбережение»). */
  powerSaving: boolean
  /** Приватное окно: тёмное в любой теме, без окраски под сайт и прозрачности. Ставит ядро. */
  privateWindow: boolean
}

export interface ThemeState extends ThemeSettings {
  resolvedMode: ResolvedMode
  scheme: Scheme
}

export const DEFAULT_THEME: Readonly<ThemeSettings> = {
  palette: DEFAULT_PALETTE,
  customAccent: null,
  mode: 'dark',
  transparency: true,
  siteTint: true,
  powerSaving: false,
  privateWindow: false,
}

/** Классы флагов на <html>, для стилей, которым нужно знать режим. */
export const THEME_CLASSES = {
  noTransparency: 'no-transparency',
  siteTint: 'site-tint',
  powerSaving: 'power-saving',
} as const

type Listener = (state: ThemeState) => void

let settings: ThemeSettings = { ...DEFAULT_THEME }
let state: ThemeState | null = null
let systemQuery: MediaQueryList | null = null
let appliedKeys: string[] = []
const listeners = new Set<Listener>()

/** Входные цвета схемы для настроек: свой акцент или готовая палитра. */
export function schemeInput(
  s: Pick<ThemeSettings, 'palette' | 'customAccent'> & { privateWindow?: boolean },
): SchemeInput {
  const { privateWindow } = s
  if (s.customAccent) return { accent: s.customAccent, privateWindow }
  const preset = PALETTES.find((p) => p.id === s.palette) ?? PALETTES[0]
  return { accent: preset.accent, accent2: preset.accent2, exactAccent: preset.exactAccent, privateWindow }
}

/** Токены для любых настроек и режима, без применения. Нужны превью и тестам. */
export function tokensFor(s: ThemeSettings, mode: ResolvedMode): Tokens {
  return schemeToTokens(computeScheme(schemeInput(s), mode), flags(s))
}

/** Окраска под сайт и прозрачность стёрли бы вид приватного окна. */
const flags = (s: ThemeSettings) => ({
  transparency: s.transparency && !s.privateWindow,
  powerSaving: s.powerSaving,
  siteTint: s.siteTint && !s.privateWindow,
})

function prefersDark(): boolean {
  return typeof matchMedia === 'function' ? matchMedia('(prefers-color-scheme: dark)').matches : true
}

function resolveMode(mode: ThemeMode): ResolvedMode {
  return mode === 'system' ? (prefersDark() ? 'dark' : 'light') : mode
}

function onSystemChange() {
  apply()
}

/** Слушаем систему только в режиме «как в системе». */
function syncSystemListener() {
  const want = settings.mode === 'system' && typeof matchMedia === 'function'
  if (want && !systemQuery) {
    systemQuery = matchMedia('(prefers-color-scheme: dark)')
    systemQuery.addEventListener('change', onSystemChange)
  } else if (!want && systemQuery) {
    systemQuery.removeEventListener('change', onSystemChange)
    systemQuery = null
  }
}

function apply() {
  const { transparency, powerSaving, siteTint } = flags(settings)
  const resolvedMode = settings.privateWindow ? 'dark' : resolveMode(settings.mode)
  const scheme = computeScheme(schemeInput(settings), resolvedMode)
  const tokens = schemeToTokens(scheme, { transparency, powerSaving })

  const root = document.documentElement
  const keys = Object.keys(tokens) as (keyof Tokens)[]
  for (const key of appliedKeys) if (!(key in tokens)) root.style.removeProperty(key)
  for (const key of keys) root.style.setProperty(key, tokens[key])
  appliedKeys = keys

  root.dataset.mode = resolvedMode
  root.style.colorScheme = resolvedMode
  root.classList.toggle(THEME_CLASSES.noTransparency, !transparency || powerSaving)
  root.classList.toggle(THEME_CLASSES.siteTint, siteTint)
  root.classList.toggle(THEME_CLASSES.powerSaving, powerSaving)

  state = { ...settings, resolvedMode, scheme }
  for (const listener of listeners) listener(state)
}

function validate(patch: Partial<ThemeSettings>) {
  if (patch.customAccent != null && !isHex(patch.customAccent)) {
    throw new TypeError(`customAccent: ожидался цвет #rrggbb, получено: ${patch.customAccent}`)
  }
  if (patch.palette && !PALETTES.some((p) => p.id === patch.palette)) {
    throw new TypeError(`Неизвестная палитра: ${patch.palette}`)
  }
}

/** Применяет тему при старте. Вызывать до монтирования интерфейса. */
export function initTheme(initial: Partial<ThemeSettings> = {}): ThemeState {
  validate(initial)
  settings = { ...DEFAULT_THEME, ...initial }
  syncSystemListener()
  apply()
  return state!
}

/** Меняет часть настроек и сразу применяет. */
export function setTheme(patch: Partial<ThemeSettings>): ThemeState {
  validate(patch)
  settings = { ...settings, ...patch }
  syncSystemListener()
  apply()
  return state!
}

export function getTheme(): ThemeState {
  if (!state) throw new Error('Тема не инициализирована: вызовите initTheme()')
  return state
}

/** Подписка на изменения темы. Возвращает функцию отписки. */
export function onThemeChange(listener: Listener): () => void {
  listeners.add(listener)
  return () => listeners.delete(listener)
}
