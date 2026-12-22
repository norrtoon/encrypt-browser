/**
 * Клавиатура в списке вкладок (role=tablist, roving tabindex):
 * стрелки вдоль списка — выбрать соседнюю, Home/End — первую/последнюю,
 * Delete/Backspace — закрыть, Alt+Shift+стрелка — перенести вкладку.
 */
export interface TabKeyActions {
  select: (id: string) => void | Promise<void>
  close: (id: string, e: KeyboardEvent) => void | Promise<void>
  move: (id: string, delta: -1 | 1) => void | Promise<void>
}

export function handleTabKey(
  e: KeyboardEvent,
  id: string,
  order: readonly string[],
  axis: 'x' | 'y',
  actions: TabKeyActions,
): boolean {
  const prev = axis === 'x' ? 'ArrowLeft' : 'ArrowUp'
  const next = axis === 'x' ? 'ArrowRight' : 'ArrowDown'
  const i = order.indexOf(id)
  const pick = (j: number) => actions.select(order[Math.max(0, Math.min(order.length - 1, j))])

  if (e.altKey && e.shiftKey && (e.key === prev || e.key === next)) {
    void actions.move(id, e.key === prev ? -1 : 1)
  } else if (e.key === prev) {
    void pick(i - 1)
  } else if (e.key === next) {
    void pick(i + 1)
  } else if (e.key === 'Home') {
    void pick(0)
  } else if (e.key === 'End') {
    void pick(order.length - 1)
  } else if (e.key === 'Delete' || e.key === 'Backspace') {
    void actions.close(id, e)
  } else {
    return false
  }
  e.preventDefault()
  return true
}
