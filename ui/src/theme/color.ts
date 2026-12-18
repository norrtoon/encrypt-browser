/**
 * Цветовая математика для тем Encrypt: sRGB ⇄ OKLab ⇄ OKLCH, отображение в гамут,
 * контраст по WCAG 2.x. Без зависимостей: формулы OKLab — Björn Ottosson
 * (https://bottosson.github.io/posts/oklab/), контраст — WCAG 2.2, §1.4.3.
 */

/** sRGB с гамма-кодированием, каналы 0..1. */
export interface Rgb {
  r: number
  g: number
  b: number
}

/** OKLCH: l 0..1, c ≥ 0 (на практике ≤ 0.37), h в градусах 0..360. */
export interface Oklch {
  l: number
  c: number
  h: number
}

const HEX_RE = /^#?([0-9a-f]{3}|[0-9a-f]{6})$/i

export function isHex(value: string): boolean {
  return HEX_RE.test(value.trim())
}

export function parseHex(value: string): Rgb {
  const match = HEX_RE.exec(value.trim())
  if (!match) throw new TypeError(`Ожидался цвет #rgb или #rrggbb, получено: ${value}`)
  let hex = match[1]
  if (hex.length === 3) hex = [...hex].map((ch) => ch + ch).join('')
  const n = Number.parseInt(hex, 16)
  return { r: ((n >> 16) & 255) / 255, g: ((n >> 8) & 255) / 255, b: (n & 255) / 255 }
}

const clamp01 = (v: number) => Math.min(1, Math.max(0, v))
const to255 = (v: number) => Math.round(clamp01(v) * 255)

export function toHex(c: Rgb): string {
  return '#' + [c.r, c.g, c.b].map((v) => to255(v).toString(16).padStart(2, '0')).join('')
}

/** Цвет с прозрачностью в синтаксисе CSS Color 4. */
export function rgba(c: Rgb, alpha: number): string {
  return `rgb(${to255(c.r)} ${to255(c.g)} ${to255(c.b)} / ${+alpha.toFixed(3)})`
}

const toLinear = (v: number) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)
const toGamma = (v: number) => (v <= 0.0031308 ? v * 12.92 : 1.055 * Math.sign(v) * Math.abs(v) ** (1 / 2.4) - 0.055)

export function rgbToOklch(c: Rgb): Oklch {
  const r = toLinear(c.r)
  const g = toLinear(c.g)
  const b = toLinear(c.b)
  const l_ = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b)
  const m_ = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b)
  const s_ = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b)
  const L = 0.2104542553 * l_ + 0.793617785 * m_ - 0.0040720468 * s_
  const A = 1.9779984951 * l_ - 2.428592205 * m_ + 0.4505937099 * s_
  const B = 0.0259040371 * l_ + 0.7827717662 * m_ - 0.808675766 * s_
  const h = (Math.atan2(B, A) * 180) / Math.PI
  return { l: L, c: Math.hypot(A, B), h: h < 0 ? h + 360 : h }
}

/** Прямое преобразование, результат может выйти за пределы sRGB. */
function oklchToRgbUnclamped({ l, c, h }: Oklch): Rgb {
  const rad = (h * Math.PI) / 180
  const A = c * Math.cos(rad)
  const B = c * Math.sin(rad)
  const l_ = l + 0.3963377774 * A + 0.2158037573 * B
  const m_ = l - 0.1055613458 * A - 0.0638541728 * B
  const s_ = l - 0.0894841775 * A - 1.291485548 * B
  const L = l_ ** 3
  const M = m_ ** 3
  const S = s_ ** 3
  return {
    r: toGamma(4.0767416621 * L - 3.3077115913 * M + 0.2309699292 * S),
    g: toGamma(-1.2684380046 * L + 2.6097574011 * M - 0.3413193965 * S),
    b: toGamma(-0.0041960863 * L - 0.7034186147 * M + 1.707614701 * S),
  }
}

const EPS = 1e-4
const inGamut = (c: Rgb) =>
  c.r >= -EPS && c.r <= 1 + EPS && c.g >= -EPS && c.g <= 1 + EPS && c.b >= -EPS && c.b <= 1 + EPS

/**
 * OKLCH → sRGB. Если цвет вне гамута, уменьшает хрому при тех же светлоте и тоне
 * (как CSS Color 4): оттенок не «уплывает», меняется только насыщенность.
 */
export function oklchToRgb(color: Oklch): Rgb {
  const l = clamp01(color.l)
  let rgb = oklchToRgbUnclamped({ ...color, l })
  if (!inGamut(rgb)) {
    let lo = 0
    let hi = color.c
    for (let i = 0; i < 20; i++) {
      const mid = (lo + hi) / 2
      const candidate = oklchToRgbUnclamped({ l, c: mid, h: color.h })
      if (inGamut(candidate)) {
        lo = mid
        rgb = candidate
      } else {
        hi = mid
      }
    }
    if (!inGamut(rgb)) rgb = oklchToRgbUnclamped({ l, c: 0, h: color.h })
  }
  return { r: clamp01(rgb.r), g: clamp01(rgb.g), b: clamp01(rgb.b) }
}

/** Относительная яркость по WCAG. */
export function luminance(c: Rgb): number {
  return 0.2126 * toLinear(c.r) + 0.7152 * toLinear(c.g) + 0.0722 * toLinear(c.b)
}

/** Контраст по WCAG, 1..21. Считается по цветам, округлённым до 8 бит, как их увидит браузер. */
export function contrast(a: Rgb, b: Rgb): number {
  const la = luminance(quantize(a))
  const lb = luminance(quantize(b))
  return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05)
}

const quantize = (c: Rgb): Rgb => ({ r: to255(c.r) / 255, g: to255(c.g) / 255, b: to255(c.b) / 255 })

/** Наложение полупрозрачного цвета на непрозрачный (как делает браузер, в гамма-пространстве sRGB). */
export function composite(top: Rgb, alpha: number, bottom: Rgb): Rgb {
  return {
    r: top.r * alpha + bottom.r * (1 - alpha),
    g: top.g * alpha + bottom.g * (1 - alpha),
    b: top.b * alpha + bottom.b * (1 - alpha),
  }
}

/** Кратчайшее расстояние между тонами, 0..180°. */
export function hueDistance(a: number, b: number): number {
  const d = Math.abs(a - b) % 360
  return d > 180 ? 360 - d : d
}
