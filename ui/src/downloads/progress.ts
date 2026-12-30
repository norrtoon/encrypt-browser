/** Подписи и сводка загрузок. */
import { bytes, count, timeLeft } from '../text'
import type { Download, DownloadError } from './types'

const ERRORS: Record<DownloadError, string> = {
  network: 'Связь прервалась',
  server: 'Сайт не отдал файл',
  save: 'Не удалось сохранить файл',
  disk: 'На диске нет места',
  access: 'Нет доступа к папке загрузок',
  missing: 'Файла больше нет на сайте',
}

/** Доля 0…1; null — размер неизвестен. */
export function fraction(d: Pick<Download, 'received' | 'total'>): number | null {
  return d.total ? Math.min(1, d.received / d.total) : null
}

export const isActive = (d: Download) => d.state === 'running' || d.state === 'paused'

export function statusText(d: Download): string {
  const size = d.total === null ? bytes(d.received) : `${bytes(d.received)} из ${bytes(d.total)}`
  switch (d.state) {
    case 'running': {
      const left = d.total !== null && d.speed ? timeLeft((d.total - d.received) / d.speed) : ''
      return [size, left].filter(Boolean).join(', ')
    }
    case 'paused':
      return `Пауза, ${size}`
    case 'failed':
      return ERRORS[d.error ?? 'network']
    case 'cancelled':
      return 'Отменена'
    case 'dangerous':
      return `Файл с ${d.host} может быть опасен`
    case 'done':
      return d.gone ? 'Файл удалён или перенесён' : `${bytes(d.received)}, ${d.host}`
  }
}

export interface Summary {
  running: number
  /** Общая доля; null — у какого-то файла размер неизвестен или загрузок нет. */
  fraction: number | null
  /** Есть ошибка или опасный файл. */
  attention: boolean
  label: string
}

/** Для кнопки в панели. */
export function summarize(list: readonly Download[]): Summary {
  const active = list.filter(isActive)
  const running = active.filter((d) => d.state === 'running').length
  const known = active.length > 0 && active.every((d) => d.total !== null)
  const part = known
    ? active.reduce((n, d) => n + d.received, 0) / Math.max(1, active.reduce((n, d) => n + d.total!, 0))
    : null
  const attention = list.some((d) => d.state === 'failed' || d.state === 'dangerous')
  const text = [
    active.length ? `загружается ${count(active.length, 'файл', 'файла', 'файлов')}` : '',
    part === null ? '' : `${Math.floor(part * 100)} %`,
    attention ? 'нужно внимание' : '',
  ].filter(Boolean)
  return { running, fraction: part, attention, label: text.length ? `Загрузки: ${text.join(', ')}` : 'Загрузки' }
}

/** Расширение для значка файла, до 4 знаков. */
export function extension(name: string): string {
  const ext = /\.([\p{L}\p{N}]{1,8})$/u.exec(name)?.[1] ?? ''
  return ext.length <= 4 ? ext.toUpperCase() : ''
}

/** Делит имя, чтобы сокращать середину: конец с расширением виден всегда, как в Finder. */
export function splitName(name: string): [string, string] {
  const chars = [...name]
  return [chars.slice(0, -8).join(''), chars.slice(-8).join('')]
}
