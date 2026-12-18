/**
 * Обои новой вкладки.
 *
 * Встроенные — лёгкие CSS-градиенты из переменных темы (Wallpaper.svelte):
 * пятна акцента и ИИ поверх --bg с заданной прозрачностью. GRADIENT_SPOTS
 * описывает самые плотные точки каждого градиента; тесты проверяют, что текст
 * поверх них держит контраст во всех палитрах.
 *
 * Свой файл: картинка уменьшается до 2560 px, хранится в IndexedDB страницы
 * (без сети), а под текстом лежит вуаль цвета --bg. Её плотность считается из
 * самых светлых и самых тёмных мест картинки так, чтобы текст держал контраст.
 */
import { composite, contrast, type Rgb } from '../theme/color'
import { AA, type Scheme } from '../theme/palette'
import type { WallpaperId } from './settings'

type Role = 'accent' | 'accent2' | 'ai'
/** Самые плотные места градиента: набор пятен, которые там накладываются. */
export const GRADIENT_SPOTS: Record<Exclude<WallpaperId, 'none' | 'custom'>, { role: Role; alpha: number }[][]> = {
  aurora: [[{ role: 'accent', alpha: 0.28 }], [{ role: 'ai', alpha: 0.2 }], [{ role: 'accent2', alpha: 0.24 }], [{ role: 'accent', alpha: 0.14 }, { role: 'ai', alpha: 0.1 }]],
  dusk: [[{ role: 'accent2', alpha: 0.28 }], [{ role: 'accent', alpha: 0.2 }]],
  mist: [[{ role: 'accent', alpha: 0.2 }]],
}

function roleColor(s: Scheme, role: Role): Rgb {
  return role === 'accent' ? s.accent.fill : role === 'accent2' ? s.accent2 : s.ai.fill
}

/** Минимальный контраст текста (основного и вторичного) поверх самых плотных мест градиента. */
export function gradientContrast(s: Scheme, id: keyof typeof GRADIENT_SPOTS): { text: number; secondary: number } {
  const backgrounds = GRADIENT_SPOTS[id].map((spot) =>
    spot.reduce((bg, layer) => composite(roleColor(s, layer.role), layer.alpha, bg), s.neutrals.bg),
  )
  const min = (fg: Rgb) => Math.min(...backgrounds.map((b) => contrast(fg, b)))
  return { text: min(s.neutrals.text), secondary: min(s.neutrals.textSecondary) }
}

/* ------------------------------------------------------------------ */
/* Своя картинка                                                       */
/* ------------------------------------------------------------------ */

/** Крайние цвета картинки: самые тёмные и самые светлые 5 % пикселей (усреднённые). */
export interface ImageStats {
  darkest: Rgb
  lightest: Rgb
}

export const MIN_VEIL = 0.25
const MAX_VEIL = 0.92

/**
 * Плотность вуали цвета --bg, при которой вторичный текст держит AA, а основной —
 * не меньше AA, и в самых светлых, и в самых тёмных местах картинки.
 */
export function veilAlpha(stats: ImageStats, s: Scheme): number {
  const n = s.neutrals
  const ok = (a: number) =>
    [stats.darkest, stats.lightest].every((c) => {
      const under = composite(n.bg, a, c)
      return contrast(n.text, under) >= AA && contrast(n.textSecondary, under) >= AA
    })
  if (ok(MIN_VEIL)) return MIN_VEIL
  let lo = MIN_VEIL
  let hi = MAX_VEIL
  if (!ok(hi)) return hi
  for (let i = 0; i < 16; i++) {
    const mid = (lo + hi) / 2
    if (ok(mid)) hi = mid
    else lo = mid
  }
  return Math.ceil(hi * 100) / 100
}

/** Крайние цвета по пикселям RGBA (из canvas.getImageData). */
export function statsFromPixels(data: Uint8ClampedArray): ImageStats {
  const px: { l: number; c: Rgb }[] = []
  for (let i = 0; i < data.length; i += 4) {
    const c = { r: data[i] / 255, g: data[i + 1] / 255, b: data[i + 2] / 255 }
    px.push({ l: 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b, c })
  }
  px.sort((a, b) => a.l - b.l)
  const k = Math.max(1, Math.round(px.length * 0.05))
  const avg = (list: { c: Rgb }[]): Rgb => ({
    r: list.reduce((s, p) => s + p.c.r, 0) / list.length,
    g: list.reduce((s, p) => s + p.c.g, 0) / list.length,
    b: list.reduce((s, p) => s + p.c.b, 0) / list.length,
  })
  return { darkest: avg(px.slice(0, k)), lightest: avg(px.slice(-k)) }
}

const MAX_SIDE = 2560
const MAX_FILE = 30 * 1024 * 1024

/** Готовит картинку: уменьшает, перекодирует в JPEG и считает крайние цвета. */
export async function prepareImage(file: File): Promise<{ blob: Blob; stats: ImageStats }> {
  if (!file.type.startsWith('image/')) throw new Error('Это не картинка')
  if (file.size > MAX_FILE) throw new Error('Файл больше 30 МБ')
  const bitmap = await createImageBitmap(file)
  const scale = Math.min(1, MAX_SIDE / Math.max(bitmap.width, bitmap.height))
  const canvas = new OffscreenCanvas(Math.round(bitmap.width * scale), Math.round(bitmap.height * scale))
  canvas.getContext('2d')!.drawImage(bitmap, 0, 0, canvas.width, canvas.height)
  const blob = await canvas.convertToBlob({ type: 'image/jpeg', quality: 0.88 })

  const small = new OffscreenCanvas(48, 48)
  const ctx = small.getContext('2d')!
  ctx.drawImage(bitmap, 0, 0, 48, 48)
  bitmap.close()
  return { blob, stats: statsFromPixels(ctx.getImageData(0, 0, 48, 48).data) }
}

/* ------------------------------------------------------------------ */
/* Хранилище картинки (IndexedDB страницы)                              */
/* ------------------------------------------------------------------ */

const DB = 'encrypt-newtab'
const STORE = 'files'
const KEY = 'wallpaper'

export interface StoredWallpaper {
  blob: Blob
  stats: ImageStats
}

function open(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const req = indexedDB.open(DB, 1)
    req.onupgradeneeded = () => req.result.createObjectStore(STORE)
    req.onsuccess = () => resolve(req.result)
    req.onerror = () => reject(req.error)
  })
}

async function tx<T>(mode: IDBTransactionMode, run: (store: IDBObjectStore) => IDBRequest<T>): Promise<T> {
  const db = await open()
  try {
    return await new Promise<T>((resolve, reject) => {
      const req = run(db.transaction(STORE, mode).objectStore(STORE))
      req.onsuccess = () => resolve(req.result)
      req.onerror = () => reject(req.error)
    })
  } finally {
    db.close()
  }
}

export const loadWallpaper = () => tx<StoredWallpaper | undefined>('readonly', (s) => s.get(KEY))
export const saveWallpaper = (value: StoredWallpaper) => tx('readwrite', (s) => s.put(value, KEY))
export const clearWallpaper = () => tx('readwrite', (s) => s.delete(KEY))
