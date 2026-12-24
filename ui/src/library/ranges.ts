/** Промежутки для очистки истории. */
import { dayStart } from '../text'
import type { TimeRange } from './types'

export type RangeId = 'hour' | 'today' | 'week' | 'month' | 'all' | 'dates'

export const RANGES: readonly { id: RangeId; name: string }[] = [
  { id: 'hour', name: 'Последний час' },
  { id: 'today', name: 'Сегодня' },
  { id: 'week', name: 'Последние 7 дней' },
  { id: 'month', name: 'Последние 30 дней' },
  { id: 'all', name: 'Всё время' },
  { id: 'dates', name: 'Выбрать даты' },
]

/** «2026-12-24» из поля даты → полночь по местному времени. */
function parseDate(value: string): number | null {
  const m = /^(\d{4,6})-(\d\d)-(\d\d)$/.exec(value)
  return m ? new Date(+m[1], +m[2] - 1, +m[3]).getTime() : null
}

/** null — даты не выбраны или перепутаны. Оба дня включительно. */
export function rangeOf(id: RangeId, now: number, dates = { from: '', to: '' }): TimeRange | null {
  switch (id) {
    case 'hour':
      return { from: now - 3_600_000, to: null }
    case 'today':
      return { from: dayStart(now), to: null }
    case 'week':
      return { from: dayStart(now, -6), to: null }
    case 'month':
      return { from: dayStart(now, -29), to: null }
    case 'all':
      return { from: null, to: null }
    case 'dates': {
      const from = parseDate(dates.from)
      const to = parseDate(dates.to)
      return from === null || to === null || from > to ? null : { from, to: dayStart(to, 1) }
    }
  }
}
