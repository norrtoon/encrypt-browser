/** Подсказки адресной строки: данные, размеры списка и выделение совпадений. */

import { urlParts } from '../chrome/url'
import { visibleText } from '../text'

/** Источники как в crates/search/src/suggest.rs; `search` — запрос поисковику. */
export type SuggestionKind = 'search' | 'history' | 'bookmark' | 'tab'

export interface Suggestion {
  id: string
  kind: SuggestionKind
  /** Для `search` — сам запрос. */
  title: string
  /** Для `search` — пустая строка. */
  url: string
  favicon: string | null
}

export const MAX_ROWS = 8
export const ROW_HEIGHT = 36
/** Высота списка для ядра: строки, отступы 4 + 4 и рамка 1 + 1. */
export const listHeight = (rows: number) => (rows ? Math.min(MAX_ROWS, rows) * ROW_HEIGHT + 10 : 0)

/** Адрес для показа: `%D0%B1` читается как «б», невидимые символы видны. */
export function address(url: string): string {
  const parts = urlParts(url)
  if (!parts) return url
  let { rest } = parts
  try {
    rest = visibleText(decodeURI(rest))
  } catch {
    // Закодировано не в UTF-8: оставляем как есть.
  }
  return parts.host + rest
}

export interface Piece {
  text: string
  hit: boolean
}

const fold = (text: string) => text.toLowerCase().replaceAll('ё', 'е')

/** Делит текст на куски, где совпавшие слова запроса помечены. Короткие слова — только в начале слова. */
export function mark(text: string, query: string): Piece[] {
  const plain = fold(text)
  const words = fold(query).split(/\s+/).filter(Boolean)
  // У редких букв строчная длиннее прописной: места совпадений съехали бы.
  if (!words.length || plain.length !== text.length) return [{ text, hit: false }]
  const hits = new Uint8Array(text.length)
  for (const word of words) {
    for (let i = plain.indexOf(word); i >= 0; i = plain.indexOf(word, i + word.length)) {
      if (word.length < 3 && i > 0 && /[\p{L}\p{N}]/u.test(plain[i - 1])) continue
      hits.fill(1, i, i + word.length)
    }
  }
  const out: Piece[] = []
  for (let i = 0, from = 0; i < text.length; i++) {
    if (i + 1 === text.length || hits[i + 1] !== hits[from]) {
      out.push({ text: text.slice(from, i + 1), hit: hits[from] === 1 })
      from = i + 1
    }
  }
  return out
}

/** Что прочитать вслух: поле ввода и список живут в разных вьюшках, связать их через ARIA нельзя. */
export function announce(item: Suggestion, index: number, total: number): string {
  const what = { search: 'искать', history: 'из истории', bookmark: 'закладка', tab: 'открытая вкладка' }[item.kind]
  return `${item.title || item.url}, ${what}, ${index + 1} из ${total}`
}
