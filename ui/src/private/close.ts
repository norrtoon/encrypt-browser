/**
 * Вопрос при закрытии последнего приватного окна. Загрузка живёт вместе с приватными данными,
 * которые это окно уносит с собой. Показывает системный диалог ядро, тексты — отсюда.
 */
import { isActive, splitName } from '../downloads/progress'
import type { Download } from '../downloads/types'
import { count, visibleText } from '../text'

export interface CloseQuestion {
  title: string
  text: string
  /** Кнопка по умолчанию: Enter и Esc. */
  stay: string
  close: string
}

const NAME_LIMIT = 48

function shortName(name: string): string {
  const safe = visibleText(name)
  if ([...safe].length <= NAME_LIMIT) return safe
  const [head, tail] = splitName(safe)
  return `${[...head].slice(0, NAME_LIMIT - 9).join('')}…${tail}`
}

/** `null` — закрывать без вопроса. */
export function closeQuestion(downloads: readonly Download[]): CloseQuestion | null {
  const active = downloads.filter(isActive)
  if (!active.length) return null
  const one = active.length === 1
  const what = one ? `Файл «${shortName(active[0].name)}» ещё не скачан.` : 'Файлы ещё не скачаны.'
  const stop = one ? 'загрузка прервётся' : 'загрузки прервутся'
  return {
    title: one ? 'Остановить загрузку?' : `Остановить ${count(active.length, 'загрузку', 'загрузки', 'загрузок')}?`,
    text: `${what} Это последнее приватное окно: если закрыть его, ${stop}, и продолжить не получится.`,
    stay: 'Не закрывать',
    close: 'Остановить и закрыть',
  }
}
