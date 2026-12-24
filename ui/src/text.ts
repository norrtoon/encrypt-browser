/** Текст для интерфейса: счёт, размеры, даты, недоверенные строки. Без зависимостей. */

// eslint-disable-next-line no-control-regex
const INVISIBLE = /[\u0000-\u0008\u000b-\u001f\u007f-\u009f\u00ad\u061c\u200b\u200e\u200f\u2028-\u202e\u2060-\u206f\ufeff]/g

/**
 * Делает видимыми невидимые символы: ими можно спрятать часть адреса или кода
 * либо развернуть текст задом наперёд.
 */
export function visibleText(text: string): string {
  return text.replace(
    INVISIBLE,
    (c) => `⟨U+${c.charCodeAt(0).toString(16).toUpperCase().padStart(4, '0')}⟩`,
  )
}

/**
 * Убирает невидимые символы. Для заголовков страниц: там они встречаются и у честных сайтов,
 * а решений по заголовку не принимают. Где важен каждый символ, нужен `visibleText`.
 */
export const plainText = (text: string) => text.replace(INVISIBLE, '')

const RULES = new Intl.PluralRules('ru')

/** «1 запись», «2 записи», «5 записей». */
export function count(n: number, one: string, few: string, many: string): string {
  const form = RULES.select(n)
  return `${n.toLocaleString('ru')} ${form === 'one' ? one : form === 'few' ? few : many}`
}

const UNITS = ['Б', 'КБ', 'МБ', 'ГБ', 'ТБ']

/** Размер файла, как в Finder: по 1000 байт. */
export function bytes(n: number): string {
  let i = 0
  let value = Math.max(0, n)
  // 999,96 КБ округлилось бы до «1 000 КБ»: переходим на следующую единицу раньше.
  while (value >= 999.95 && i < UNITS.length - 1) {
    value /= 1000
    i++
  }
  return `${value.toLocaleString('ru', { maximumFractionDigits: i > 1 && value < 100 ? 1 : 0 })} ${UNITS[i]}`
}

/** Сколько осталось: грубо, чтобы число не прыгало. */
export function timeLeft(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds < 0) return ''
  if (seconds < 60) return `осталось ${Math.max(5, Math.ceil(seconds / 5) * 5)} с`
  const minutes = Math.round(seconds / 60)
  if (minutes < 60) return `осталось ${minutes} мин`
  return `осталось ${Math.floor(minutes / 60)} ч${minutes % 60 ? ` ${minutes % 60} мин` : ''}`
}

const DAY = new Intl.DateTimeFormat('ru', { weekday: 'long', day: 'numeric', month: 'long' })
const DAY_YEAR = new Intl.DateTimeFormat('ru', { day: 'numeric', month: 'long', year: 'numeric' })
const TIME = new Intl.DateTimeFormat('ru', { hour: '2-digit', minute: '2-digit' })

/** Полночь дня, в котором лежит `at`, по местному времени. */
export function dayStart(at: number, shift = 0): number {
  const d = new Date(at)
  return new Date(d.getFullYear(), d.getMonth(), d.getDate() + shift).getTime()
}

export function dayTitle(at: number, now: number): string {
  const day = dayStart(at)
  if (day === dayStart(now)) return 'Сегодня'
  if (day === dayStart(now, -1)) return 'Вчера'
  const text = (new Date(at).getFullYear() === new Date(now).getFullYear() ? DAY : DAY_YEAR).format(at)
  return text.charAt(0).toUpperCase() + text.slice(1)
}

export const timeOf = (at: number) => TIME.format(at)

/** Адрес для ссылки: только http(s). Остальное (javascript:, data:) ссылкой не становится. */
export function safeHref(url: string): string | undefined {
  return /^https?:\/\//i.test(url) && URL.canParse(url) ? url : undefined
}
