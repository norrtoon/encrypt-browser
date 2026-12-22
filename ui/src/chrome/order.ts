/** Порядок вкладок: чистые функции для перетаскивания (`MoveTab { id, index }`). */

/** Переносит элемент на позицию `index` (позиция считается после удаления, как в ядре). */
export function applyMove<T extends { id: string }>(list: readonly T[], id: string, index: number): T[] {
  const item = list.find((x) => x.id === id)
  if (!item) return [...list]
  const next = list.filter((x) => x.id !== id)
  next.splice(index, 0, item)
  return next
}

/** Новый порядок части списка (закреплённые или обычные): остальные остаются на местах. */
export function reorderSubset(order: readonly string[], ids: readonly string[]): string[] {
  const set = new Set(ids)
  if (order.filter((id) => set.has(id)).length !== ids.length) return [...order]
  let k = 0
  return order.map((id) => (set.has(id) ? ids[k++] : id))
}

/** Какой один элемент и куда перенесли; `null`, если порядок тот же. */
export function findMove(
  before: readonly string[],
  after: readonly string[],
): { id: string; index: number } | null {
  const first = before.findIndex((id, i) => id !== after[i])
  if (first < 0) return null
  let last = before.length - 1
  while (before[last] === after[last]) last--
  // Перенос влево: последний элемент отрезка оказался первым; вправо — наоборот.
  return after[first] === before[last]
    ? { id: before[last], index: first }
    : { id: before[first], index: last }
}
