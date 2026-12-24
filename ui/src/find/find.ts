/** Поиск по странице. Ищет ядро, интерфейс показывает состояние. */

export interface FindResult {
  /** Номер выделенного совпадения с единицы; 0 — ещё не выбрано. */
  current: number
  total: number
  /** false — страница ещё просматривается, число растёт. */
  final: boolean
}

export type FindDirection = 1 | -1

/** Размер варианта «окошко поверх страницы», без тени. */
export const FIND_WIDTH = 360
export const FIND_HEIGHT = 46

export interface FindStatus {
  text: string
  /** Для VoiceOver. Растущее число не проговариваем. */
  spoken: string
  missing: boolean
}

const format = (n: number) => n.toLocaleString('ru')

/** `result === null` — ядро ещё не ответило на этот запрос. */
export function findStatus(query: string, result: FindResult | null): FindStatus {
  if (!query) return { text: '', spoken: '', missing: false }
  if (!result || (!result.final && !result.total)) return { text: 'Ищем…', spoken: '', missing: false }
  if (!result.total) return { text: 'Не найдено', spoken: 'Не найдено', missing: true }
  const text = `${format(result.current)} из ${format(result.total)}`
  return result.final
    ? { text, spoken: `Совпадение ${text}`, missing: false }
    : { text: `${text}+`, spoken: '', missing: false }
}
